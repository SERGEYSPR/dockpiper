use super::{App, AppMsg, Destination, MainPage};
use crate::domain::{
    ActionOutcome, BatchActionResult, BatchOverall, ComposeProjectName, ConnectionState,
    ContainerId, DeletionOutcome, GatewayError, ImageId, ImageRemovalRecord, ImageRemovalResult,
    ProjectDeletionOverall, ProjectDeletionResult, ResourceCategory, ResourceFreshness, VolumeName,
    VolumeRemovalResult,
};
use relm4::{ComponentSender, gtk, gtk::prelude::*};
use std::time::Duration;

#[derive(PartialEq)]
pub(super) enum Target {
    Action(Vec<ContainerId>),
    Project(ComposeProjectName, Vec<ContainerId>),
    Image(ImageId),
    Volume(VolumeName),
    Networks,
    Global,
}

impl Target {
    fn matches(&self, destination: &Destination) -> bool {
        match (self, destination) {
            (
                Self::Action(_) | Self::Project(..),
                Destination::List(MainPage::Containers | MainPage::Overview),
            )
            | (Self::Image(_), Destination::List(MainPage::Images))
            | (Self::Networks, Destination::List(MainPage::Networks))
            | (Self::Volume(_), Destination::List(MainPage::Volumes))
            | (Self::Global, _) => true,
            (Self::Action(ids) | Self::Project(_, ids), Destination::Container(c)) => {
                ids.contains(&c.selection.container_id)
            }
            (Self::Project(key, _), Destination::Project(selected)) => key == selected,
            (Self::Image(id), Destination::Image(detail)) => *id == detail.key,
            (Self::Volume(name), Destination::Volume(detail)) => *name == detail.key,
            _ => false,
        }
    }
}

pub(super) struct Notice {
    target: Target,
    title: String,
    details: String,
    success: bool,
    retry: Option<ProjectDeletionResult>,
}

impl Notice {
    pub(super) fn started(id: &ContainerId) -> Self {
        Self {
            target: Target::Global,
            title: format!("Started container {}", id.display_short()),
            details: format!("Container ID  {id}"),
            success: true,
            retry: None,
        }
    }

    pub(super) fn tagged(id: ImageId, exact: &str, result: Result<(), GatewayError>) -> Self {
        match result {
            Ok(()) => Self {
                title: format!("Added local tag {exact}"),
                details: format!("Image ID  {id}"),
                target: Target::Image(id),
                success: true,
                retry: None,
            },
            Err(error) => Self::error(
                Target::Image(id),
                format!("Could not confirm {exact}"),
                &error,
            ),
        }
    }

    pub(super) fn missing_search_result() -> Self {
        Self {
            target: Target::Global,
            title: "This resource is no longer in the current inventory.".into(),
            details: "Open Search again to see the latest Engine resources.".into(),
            success: false,
            retry: None,
        }
    }

    pub(super) fn missing_network(id: &crate::domain::NetworkId) -> Self {
        Self {
            target: Target::Networks,
            title: format!("Network {} is no longer listed.", id.display_short()),
            details: format!("The Engine no longer reports network {id}."),
            success: false,
            retry: None,
        }
    }

    pub(super) fn error(target: Target, title: String, error: &GatewayError) -> Self {
        Self {
            target,
            title,
            details: error.safe_message.to_string(),
            success: false,
            retry: None,
        }
    }

    pub(super) fn action(result: &BatchActionResult, project: Option<ComposeProjectName>) -> Self {
        let ids = result
            .targets
            .iter()
            .map(|t| t.container_id.clone())
            .collect();
        let target = match project {
            Some(key) => Target::Project(key, ids),
            None => Target::Action(ids),
        };
        let action = result
            .targets
            .first()
            .map_or("action", |t| t.action.display());
        let names = match &result.targets[..] {
            [one] => one.display_name.clone(),
            many => format!("{} containers", many.len()),
        };
        let outcome = match result.overall {
            BatchOverall::Success => "completed",
            BatchOverall::CompletedWithErrors => "completed with errors",
            BatchOverall::Cancelled => "cancelled",
        };
        let details = result
            .targets
            .iter()
            .map(|t| {
                format!(
                    "{} · {}\n{} — {} {}",
                    t.display_name,
                    t.container_id,
                    t.action.display(),
                    match t.outcome {
                        ActionOutcome::Succeeded => "succeeded",
                        ActionOutcome::Failed => "failed",
                        ActionOutcome::Skipped => "skipped",
                        ActionOutcome::Cancelled => "cancelled",
                    },
                    t.error.as_ref().map_or(String::new(), ToString::to_string)
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        Self {
            target,
            title: format!("{names} · {action} {outcome}"),
            details,
            success: result.overall == BatchOverall::Success,
            retry: None,
        }
    }

    pub(super) fn project(result: ProjectDeletionResult) -> Self {
        let project = &result.plan.project_key;
        let target = Target::Project(
            project.clone(),
            result
                .plan
                .containers
                .iter()
                .map(|t| t.container_id.clone())
                .collect(),
        );
        let outcome = match result.overall {
            ProjectDeletionOverall::Succeeded => "cleanup completed",
            ProjectDeletionOverall::CompletedWithErrors => "cleanup completed with errors",
            ProjectDeletionOverall::Cancelled => "cleanup cancelled",
            ProjectDeletionOverall::ReconciliationRequired => "review changes and confirm again",
        };
        let title = format!("{} · {outcome}", project.as_str());
        let mut details = result.summary.clone();
        // Put failures first in the scrollable report, even for large projects.
        let mut targets: Vec<_> = result.target_results.iter().collect();
        targets.sort_by_key(|target| target.error.is_none());
        for t in targets {
            use std::fmt::Write;
            let outcome = match t.outcome {
                DeletionOutcome::Succeeded => "succeeded",
                DeletionOutcome::AlreadyAbsent => "already absent",
                DeletionOutcome::Skipped => "skipped",
                DeletionOutcome::Failed => "failed",
                DeletionOutcome::Cancelled => "cancelled",
            };
            let _ = write!(
                details,
                "\n\n{} · {}\n{} — {outcome}",
                t.display_name,
                t.resource_id,
                t.phase.display()
            );
            if let Some(error) = &t.error {
                let _ = write!(details, " ({error})");
            }
        }
        Self {
            target,
            title,
            details,
            success: result.overall == ProjectDeletionOverall::Succeeded,
            retry: (!result.remaining_retry_targets.is_empty()).then_some(result),
        }
    }

    pub(super) fn image(result: &ImageRemovalResult) -> Self {
        let target = Target::Image(result.plan.image_id.clone());
        let reference = &result.plan.exact_reference;
        if let Some(error) = &result.error {
            return Self::error(target, format!("Could not remove {reference}"), error);
        }
        let details = result
            .records
            .iter()
            .map(|record| match record {
                ImageRemovalRecord::Untagged(tag) => format!("Untagged {tag}"),
                ImageRemovalRecord::Deleted(id) => format!("Deleted content {id}"),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let title = if result
            .records
            .iter()
            .any(|r| matches!(r, ImageRemovalRecord::Deleted(_)))
        {
            format!("Deleted content for {reference}")
        } else if result.records.is_empty() {
            format!("No removal records for {reference}")
        } else {
            format!("Untagged {reference}")
        };
        Self {
            target,
            title,
            details: if details.is_empty() {
                "Docker returned no untag or deletion records.".into()
            } else {
                details
            },
            success: true,
            retry: None,
        }
    }

    pub(super) fn network_link(
        link: &crate::domain::NetworkLink,
        result: Result<(), crate::domain::GatewayError>,
    ) -> Self {
        let peers = format!("{} · {}", link.container_name, link.network_name);
        if let Err(error) = result {
            return Self::error(
                Target::Global,
                format!("Could not confirm attachment change for {peers}"),
                &error,
            );
        }
        let action = if link.disconnecting() {
            "Disconnected"
        } else {
            "Connected"
        };
        Self {
            title: format!("{action} {peers}"),
            target: Target::Global,
            details: format!("Container  {}\nNetwork  {}", link.container, link.network),
            success: true,
            retry: None,
        }
    }

    pub(super) fn network_created(name: &str, id: &crate::domain::NetworkId) -> Self {
        Self {
            title: format!("Created network {name}"),
            target: Target::Global,
            details: format!("Network ID  {id}"),
            success: true,
            retry: None,
        }
    }

    pub(super) fn volume_created(name: VolumeName) -> Self {
        Self {
            title: format!("Created volume {name}"),
            target: Target::Volume(name),
            details: String::new(),
            success: true,
            retry: None,
        }
    }

    pub(super) fn volume(result: &VolumeRemovalResult) -> Self {
        let name = &result.plan.volume_name;
        let target = Target::Volume(name.clone());
        if let Some(error) = &result.error {
            return Self::error(target, format!("Could not remove {name}"), error);
        }
        Self {
            target,
            title: format!("Removed volume {name}"),
            details: String::new(),
            success: true,
            retry: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Feedback {
    serial: u64,
    notices: Vec<(u64, Notice)>,
}

impl Feedback {
    pub(super) fn clear(&mut self) {
        self.notices.clear();
    }
    pub(super) fn dismiss(&mut self, id: u64) {
        self.notices.retain(|(key, _)| *key != id);
    }
    pub(super) fn next(&mut self, id: u64) {
        if let Some(index) = self.notices.iter().position(|(key, _)| *key == id) {
            let item = self.notices.remove(index);
            self.notices.insert(0, item);
        }
    }
    pub(super) fn retry(&self, id: u64) -> Option<&ProjectDeletionResult> {
        self.notices
            .iter()
            .find(|(key, _)| *key == id)?
            .1
            .retry
            .as_ref()
    }
    pub(super) fn push(&mut self, notice: Notice, sender: &ComponentSender<App>) {
        self.serial += 1;
        let id = self.serial;
        self.notices.retain(|(_, old)| old.target != notice.target);
        if notice.success {
            let input = sender.input_sender().clone();
            gtk::glib::timeout_add_local_once(Duration::from_secs(4), move || {
                let _ = input.send(AppMsg::Dismiss(id));
            });
        }
        self.notices.push((id, notice));
    }
}

pub(super) fn empty_message(freshness: ResourceFreshness, filtered: bool, name: &str) -> String {
    match freshness {
        ResourceFreshness::Loading | ResourceFreshness::Refreshing => format!("Loading {name}…"),
        ResourceFreshness::Unavailable | ResourceFreshness::Stale => {
            format!("No saved {name} to display.")
        }
        ResourceFreshness::Fresh if filtered => format!("No {name} match the current filters."),
        ResourceFreshness::Fresh => format!("No {name} on this Engine."),
    }
}

fn category_problem<T>(name: &str, category: &ResourceCategory<T>) -> Option<String> {
    let state = match category.freshness {
        ResourceFreshness::Stale if !category.values.is_empty() => "stale data",
        ResourceFreshness::Unavailable | ResourceFreshness::Stale => "unavailable",
        _ => return None,
    };
    let reason = category
        .last_error
        .as_ref()
        .map_or("", |error| error.safe_message.as_ref());
    Some(format!("{name} · {state}. {reason}"))
}

fn problem(app: &App) -> Option<String> {
    let view = &app.view;
    if app.destination.parent() != MainPage::Settings
        && matches!(
            view.connection,
            ConnectionState::Disconnected(_) | ConnectionState::Reconnecting { .. }
        )
    {
        return Some(super::connection_text(&view.connection));
    }
    let snapshot = &view.snapshot;
    match app.destination.parent() {
        MainPage::Settings | MainPage::Overview | MainPage::Builds => None,
        MainPage::Containers => {
            category_problem("Containers", &snapshot.containers).or_else(|| {
                category_problem("Networks", &snapshot.networks)
                    .map(|s| format!("{s} Project cleanup disabled."))
            })
        }
        MainPage::Networks => category_problem("Networks", &snapshot.networks),
        MainPage::Images => category_problem("Images", &snapshot.images).or_else(|| {
            category_problem("Containers", &snapshot.containers)
                .map(|s| format!("{s} Image removal disabled."))
        }),
        MainPage::Volumes => category_problem("Volumes", &snapshot.volumes).or_else(|| {
            category_problem("Containers", &snapshot.containers)
                .map(|s| format!("{s} Volume removal disabled."))
        }),
    }
}

pub(super) struct FeedbackView {
    warning: gtk::Box,
    reason: gtk::Label,
    banner: gtk::Box,
    title: gtk::Label,
    details: gtk::Label,
    menu: gtk::MenuButton,
    retry: gtk::Button,
    next: gtk::Button,
    current: std::rc::Rc<std::cell::Cell<u64>>,
}

impl FeedbackView {
    pub(super) fn append_to(content: &gtk::Box, sender: &ComponentSender<App>) -> Self {
        let row = || {
            let container = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            container.add_css_class("result-banner");
            let label = gtk::Label::builder()
                .xalign(0.)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .build();
            container.append(&label);
            content.append(&container);
            (container, label)
        };
        let (warning, reason) = row();
        warning.set_accessible_role(gtk::AccessibleRole::Alert);
        let refresh = gtk::Button::with_label("Retry");
        let input = sender.input_sender().clone();
        refresh.connect_clicked(move |_| {
            let _ = input.send(AppMsg::Refresh);
        });
        warning.append(&refresh);
        let (banner, title) = row();
        banner.set_accessible_role(gtk::AccessibleRole::Status);
        let details = gtk::Label::builder()
            .xalign(0.)
            .selectable(true)
            .focusable(false)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build();
        let scroll = gtk::ScrolledWindow::builder()
            .child(&details)
            .min_content_width(320)
            .max_content_height(260)
            .propagate_natural_height(true)
            .build();
        let popover = gtk::Popover::new();
        popover.set_child(Some(&scroll));
        let menu = gtk::MenuButton::builder()
            .label("Details")
            .popover(&popover)
            .build();
        banner.append(&menu);
        let retry = gtk::Button::with_label("Retry network cleanup");
        retry.add_css_class("destructive-action");
        let next = gtk::Button::new();
        let dismiss = gtk::Button::from_icon_name("window-close-symbolic");
        dismiss.set_tooltip_text(Some("Dismiss result"));
        dismiss.update_property(&[gtk::accessible::Property::Label("Dismiss result")]);
        dismiss.add_css_class("flat");
        let current = std::rc::Rc::new(std::cell::Cell::new(0));
        for (button, message) in [
            (&retry, AppMsg::RetryProjectNetworks as fn(u64) -> AppMsg),
            (&next, AppMsg::NextNotice),
            (&dismiss, AppMsg::Dismiss),
        ] {
            let input = sender.input_sender().clone();
            let id = current.clone();
            button.connect_clicked(move |_| {
                let _ = input.send(message(id.get()));
            });
            banner.append(button);
        }
        Self {
            warning,
            reason,
            banner,
            title,
            details,
            menu,
            retry,
            next,
            current,
        }
    }

    pub(super) fn update(&self, app: &App) {
        let problem = problem(app);
        self.warning.set_visible(problem.is_some());
        if let Some(reason) = problem {
            self.warning
                .update_property(&[gtk::accessible::Property::Label(&reason)]);
            self.reason.set_label(&reason);
            self.reason.set_tooltip_text(Some(&reason));
        }
        let mut applicable = app
            .feedback
            .notices
            .iter()
            .rev()
            .filter(|(_, n)| n.target.matches(&app.destination));
        let Some((id, notice)) = applicable.next() else {
            self.banner.set_visible(false);
            return;
        };
        self.banner.set_visible(true);
        if self.current.replace(*id) != *id {
            self.menu.popdown();
            self.banner
                .update_property(&[gtk::accessible::Property::Label(&notice.title)]);
            self.title.set_label(&notice.title);
            self.title.set_tooltip_text(Some(&notice.title));
            self.details.set_label(&notice.details);
            self.menu.set_visible(!notice.details.is_empty());
            self.retry.set_visible(notice.retry.is_some());
        }
        if let Some(result) = &notice.retry {
            self.retry.set_sensitive(
                app.can_delete_projects()
                    && !app.project_deleting.contains(&result.plan.project_key),
            );
        }
        let others = applicable.count();
        self.next.set_visible(others > 0);
        self.next.set_label(&format!("Next ({others} more)"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Detail, ReadGeneration};
    use crate::domain::{
        ActionKind, ActionRequest, ConnectionGeneration, ContainerTarget, GatewayErrorKind,
    };
    #[test]
    fn action_result_never_hides_partial_failure() {
        let target = ContainerTarget {
            container_id: ContainerId::new("example").unwrap(),
            display_name: "api".into(),
        };
        let mut result = BatchActionResult::unavailable(
            &ActionRequest::new(
                ActionKind::Start,
                vec![
                    target.clone(),
                    ContainerTarget {
                        container_id: ContainerId::new("other").unwrap(),
                        display_name: "db".into(),
                    },
                ],
            ),
            &GatewayError::new(GatewayErrorKind::Conflict, "Busy"),
        );
        result.targets[0].outcome = ActionOutcome::Succeeded;
        result.targets[0].error = None;
        let notice = Notice::action(&result, None);
        assert!(!notice.success);
        assert!(notice.title.contains("with errors"));
        assert!(notice.details.contains("db · other\nstart — failed Busy"));
        assert!(
            notice
                .target
                .matches(&Destination::List(MainPage::Containers))
        );
        assert!(!notice.target.matches(&Destination::List(MainPage::Images)));
        let key = ComposeProjectName::new("Storefront").unwrap();
        let scoped = Notice::action(&result, Some(key.clone()));
        assert!(scoped.target.matches(&Destination::Project(key)));
        assert!(!scoped.target.matches(&Destination::Project(
            ComposeProjectName::new("storefront").unwrap()
        )));
        assert!(
            scoped
                .target
                .matches(&Destination::List(MainPage::Containers))
        );
    }

    #[test]
    fn volume_failure_belongs_to_the_exact_volume_and_its_list() {
        let target = Target::Volume(VolumeName::new("data").unwrap());
        let detail = |name| {
            Destination::Volume(Detail::new(
                VolumeName::new(name).unwrap(),
                ReadGeneration {
                    connection: ConnectionGeneration(1),
                    selection: 1,
                },
            ))
        };
        assert!(target.matches(&Destination::List(MainPage::Volumes)));
        assert!(target.matches(&detail("data")));
        assert!(!target.matches(&detail("other")));
        assert!(!target.matches(&Destination::List(MainPage::Containers)));
    }

    #[test]
    fn failed_refresh_cannot_look_like_a_filter_miss() {
        let mut category = ResourceCategory::with_values(vec![1]);
        let error = GatewayError::new(GatewayErrorKind::DaemonUnavailable, "Lost connection");
        category.fail(error.clone());
        assert!(
            category_problem("Images", &category)
                .unwrap()
                .contains("stale")
        );
        category.succeed(vec![]);
        assert!(category_problem("Images", &category).is_none());
        category.fail(error);
        assert!(
            category_problem("Images", &category)
                .unwrap()
                .contains("unavailable")
        );
        assert_ne!(
            empty_message(category.freshness, true, "images"),
            empty_message(ResourceFreshness::Fresh, true, "images")
        );
    }
}
