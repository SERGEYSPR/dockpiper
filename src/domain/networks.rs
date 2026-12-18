use super::{
    ContainerId, ContainerState, ContainerSummary, GatewayError, GatewayErrorKind, NetworkId,
    NetworkRange, NetworkSummary,
};
use std::net::Ipv4Addr;

/// A reviewed change to a single pair. A disconnect also pins the endpoint
/// incarnation so a disconnect/reconnect invalidates the previous review.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetworkLink {
    pub(crate) network: NetworkId,
    pub(crate) network_name: String,
    pub(crate) container: ContainerId,
    pub(crate) container_name: String,
    endpoint: Option<String>,
}

fn full_id(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

impl NetworkLink {
    pub fn eligible(network: &NetworkSummary) -> bool {
        full_id(network.id.as_str())
            && network.scope.as_deref() == Some("local")
            && network.driver.as_deref() == Some("bridge")
            && network.ingress == Some(false)
            && !matches!(network.name.as_str(), "" | "bridge" | "none" | "host")
            && network.endpoints.is_some()
    }

    /// Only offer a change when both sides agree on current membership.
    pub fn review(network: &NetworkSummary, container: &ContainerSummary) -> Option<Self> {
        if !Self::eligible(network)
            || !full_id(container.id.as_str())
            || container.state != ContainerState::Running
        {
            return None;
        }
        let endpoint = match network.endpoints.as_ref()?.get(container.id.as_str()) {
            Some(peer) => Some(peer.endpoint_id.clone().filter(|id| full_id(id))?),
            None => None,
        };
        let mut attached = false;
        for link in &container.networks {
            if matches!(link.name.as_str(), "none" | "host") {
                return None;
            }
            if link.name == network.name || link.id.as_ref() == Some(&network.id) {
                if attached || link.name != network.name || link.id.as_ref() != Some(&network.id) {
                    return None;
                }
                attached = true;
            }
        }
        (attached == endpoint.is_some()).then(|| Self {
            network: network.id.clone(),
            network_name: network.name.clone(),
            container: container.id.clone(),
            container_name: container.names.first().map_or_else(
                || container.id.to_string(),
                |s| s.trim_start_matches('/').to_owned(),
            ),
            endpoint,
        })
    }

    pub fn disconnecting(&self) -> bool {
        self.endpoint.is_some()
    }

    pub(crate) fn check(
        &self,
        network: &NetworkSummary,
        containers: &[ContainerSummary],
        completed: bool,
    ) -> Result<(), GatewayError> {
        let mut matches = containers.iter().filter(|c| c.id == self.container);
        if let Some(current) = matches.next().and_then(|c| Self::review(network, c)) {
            let expected = if completed {
                current.disconnecting() != self.disconnecting()
            } else {
                current.endpoint == self.endpoint
            };
            if matches.next().is_none()
                && expected
                && current.network == self.network
                && current.network_name == self.network_name
                && current.container_name == self.container_name
            {
                return Ok(());
            }
        }
        Err(Self::conflict())
    }

    pub(crate) fn conflict() -> GatewayError {
        GatewayError::new(
            GatewayErrorKind::Conflict,
            "The container, network or attachment changed. Review both resources before trying again.",
        )
    }
}

#[derive(Clone, Debug)]
pub struct NewNetwork {
    name: String,
    internal: bool,
    range: Option<NetworkRange>,
}

// Inclusive bounds let us check containment and overlap in either direction.
fn cidr(value: &str) -> Option<(Ipv4Addr, Ipv4Addr)> {
    let (base, prefix) = value.split_once('/')?;
    let base = base.parse::<Ipv4Addr>().ok()?;
    let bits = prefix.parse::<u8>().ok()?;
    if bits > 32 || bits.to_string() != prefix {
        return None;
    }
    let hosts = u32::MAX.checked_shr(bits.into()).unwrap_or_default();
    (u32::from(base) & hosts == 0).then_some((base, (u32::from(base) | hosts).into()))
}

fn invalid(message: &'static str) -> GatewayError {
    GatewayError::new(GatewayErrorKind::InvalidRequest, message)
}

impl NewNetwork {
    /// A local bridge with automatic addressing or one private IPv4 subnet.
    ///
    /// # Errors
    /// Rejects invalid names, noncanonical ranges and unusable gateways.
    pub fn parse(
        name: &str,
        subnet: &str,
        pool: &str,
        gateway: &str,
        internal: bool,
    ) -> Result<Self, GatewayError> {
        if !(1..=255).contains(&name.len())
            || !name.as_bytes()[0].is_ascii_alphanumeric()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
            || matches!(name, "host" | "none" | "bridge")
        {
            return Err(invalid(
                "Use an unused name starting with a letter or digit. Only ASCII letters, digits, dots, underscores and hyphens are allowed.",
            ));
        }
        let mut request = Self {
            name: name.into(),
            internal,
            range: None,
        };
        if subnet.is_empty() && pool.is_empty() && gateway.is_empty() {
            return Ok(request);
        }
        let (first, last) = cidr(subnet)
            .filter(|(a, b)| a.is_private() && b.is_private() && u32::from(*b) - u32::from(*a) >= 3)
            .ok_or_else(|| invalid("Use a private IPv4 subnet with at least four addresses."))?;
        if !pool.is_empty()
            && !cidr(pool)
                .is_some_and(|(a, b)| first <= a && b <= last && u32::from(b) - u32::from(a) >= 3)
        {
            return Err(invalid(
                "Use a CIDR range of at least four addresses inside the subnet.",
            ));
        }
        if !gateway.is_empty()
            && !gateway
                .parse::<Ipv4Addr>()
                .is_ok_and(|g| first < g && g < last)
        {
            return Err(invalid(
                "Choose an IPv4 host inside the subnet, excluding the network and broadcast addresses.",
            ));
        }
        request.range = Some(NetworkRange {
            subnet: Some(subnet.into()),
            ip_range: (!pool.is_empty()).then(|| pool.into()),
            gateway: (!gateway.is_empty()).then(|| gateway.into()),
        });
        Ok(request)
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn internal(&self) -> bool {
        self.internal
    }
    pub fn range(&self) -> Option<&NetworkRange> {
        self.range.as_ref()
    }

    /// # Errors
    /// Rejects a name or subnet already used in the supplied inventory.
    pub fn check(&self, networks: &[NetworkSummary]) -> Result<(), GatewayError> {
        if networks.iter().any(|net| net.name == self.name) {
            return Err(GatewayError::new(
                GatewayErrorKind::Conflict,
                "This network name is already in use.",
            ));
        }
        if let Some((first, last)) = self
            .range()
            .and_then(|r| r.subnet.as_deref())
            .and_then(cidr)
        {
            for range in networks.iter().flat_map(|net| &net.ranges) {
                if let Some(subnet) = &range.subnet {
                    if cidr(subnet).is_some_and(|(a, b)| a <= last && first <= b) {
                        return Err(GatewayError::new(
                            GatewayErrorKind::Conflict,
                            format!("The subnet overlaps {subnet}. Choose another subnet."),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn confirms(&self, id: &NetworkId, network: &NetworkSummary) -> bool {
        network.id == *id
            && network.name == self.name
            && network.driver.as_deref() == Some("bridge")
            && network.scope.as_deref() == Some("local")
            && network.internal == Some(self.internal)
            && !network.labels.contains_key(super::COMPOSE_PROJECT_LABEL)
            && self.range().is_none_or(|wanted| {
                network.ranges.iter().any(|got| {
                    got.subnet == wanted.subnet
                        && got.ip_range == wanted.ip_range
                        && (wanted.gateway.is_none() || got.gateway == wanted.gateway)
                })
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_addresses_and_names() {
        for name in [
            "",
            " host",
            "bridge",
            "none",
            "host",
            "/a",
            "-x",
            "a b",
            &"x".repeat(256),
        ] {
            assert!(NewNetwork::parse(name, "", "", "", false).is_err());
        }
        for subnet in [
            "10.0.0.1/24",
            "2001:db8::/32",
            "10.0.0.0/33",
            "10.0.0.0/31",
            "0.0.0.0/0",
            "172.16.0.0/11",
            "8.8.8.0/24",
            "10.0.0.0/+8",
        ] {
            assert!(NewNetwork::parse("test", subnet, "", "", false).is_err());
        }
        for gateway in ["10.0.0.0", "10.0.0.255", "10.0.1.1", "bad"] {
            assert!(NewNetwork::parse("test", "10.0.0.0/24", "", gateway, false).is_err());
        }
        for pool in ["10.0.0.0/23", "10.0.0.3/26", "10.0.1.0/26", "10.0.0.1/32"] {
            assert!(NewNetwork::parse("test", "10.0.0.0/24", pool, "", false).is_err());
        }
        assert!(NewNetwork::parse("test", "", "", "10.0.0.1", false).is_err());
        assert!(NewNetwork::parse("test", "", "10.0.0.0/24", "", false).is_err());
    }

    #[test]
    fn exact_identity_and_overlap_in_both_directions() {
        let request = NewNetwork::parse(
            "storefront_default",
            "10.0.0.0/24",
            "10.0.0.128/25",
            "10.0.0.1",
            true,
        )
        .unwrap();
        let id = NetworkId::new("abcdef012345a").unwrap();
        let mut network = NetworkSummary {
            id: id.clone(),
            name: request.name().into(),
            driver: Some("bridge".into()),
            scope: Some("local".into()),
            internal: Some(true),
            attachable: None,
            ingress: None,
            labels: std::collections::BTreeMap::new(),
            ranges: vec![request.range.unwrap()],
            endpoints: None,
        };
        let request = NewNetwork::parse(&network.name, "", "", "", true).unwrap();
        assert!(request.confirms(&id, &network));
        assert!(!request.confirms(&NetworkId::new("abcdef012345b").unwrap(), &network));
        network.labels.insert(
            crate::domain::COMPOSE_PROJECT_LABEL.into(),
            "storefront".into(),
        );
        assert!(!request.confirms(&id, &network));
        let inventory = [network];
        assert!(request.check(&inventory).is_err());
        for subnet in ["10.0.0.0/24", "10.0.0.0/16", "10.0.0.128/25"] {
            assert!(
                NewNetwork::parse("other", subnet, "", "", false)
                    .unwrap()
                    .check(&inventory)
                    .is_err()
            );
        }
        NewNetwork::parse("other", "10.0.1.0/24", "", "", false)
            .unwrap()
            .check(&inventory)
            .unwrap();
    }
}
