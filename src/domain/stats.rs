use std::{collections::VecDeque, time::Duration};

const MAX_AGE: Duration = Duration::from_mins(5);
const MAX_POINTS: usize = 600;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContainerStatsSample {
    /// Engine collection time since the Unix epoch, independent of stream delivery.
    pub read_at: Option<Duration>,
    pub cpu_total: Option<u64>,
    pub system_cpu: Option<u64>,
    pub online_cpus: Option<u32>,
    pub memory_usage: Option<u64>,
    pub memory_limit: Option<u64>,
    pub network_rx: Option<u64>,
    pub network_tx: Option<u64>,
    pub block_read: Option<u64>,
    pub block_write: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContainerStatsView {
    pub at: Duration,
    pub cpu_percent: Option<f64>,
    pub memory_usage: Option<u64>,
    pub memory_limit: Option<u64>,
    pub network_rx: Option<u64>,
    pub network_tx: Option<u64>,
    pub block_read: Option<u64>,
    pub block_write: Option<u64>,
    pub rx_per_second: Option<f64>,
    pub tx_per_second: Option<f64>,
    pub read_per_second: Option<f64>,
    pub write_per_second: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct StatsHistory {
    previous: Option<ContainerStatsSample>,
    points: VecDeque<ContainerStatsView>,
}

impl StatsHistory {
    pub fn points(&self) -> &VecDeque<ContainerStatsView> {
        &self.points
    }

    pub fn push(&mut self, sample: ContainerStatsSample) {
        let mut point = derive_stats(self.previous.as_ref(), &sample);
        // Keep a gap on the existing axis when a timestamp is unavailable
        // or out of order. An invalid interval cannot supply the next baseline.
        if let Some(last) = self.points.back() {
            point.at = point.at.max(last.at);
        }
        self.previous = sample.read_at.filter(|at| *at == point.at).map(|_| sample);
        while self.points.len() >= MAX_POINTS
            || self
                .points
                .front()
                .is_some_and(|first| point.at.saturating_sub(first.at) > MAX_AGE)
        {
            self.points.pop_front();
        }
        self.points.push_back(point);
    }
}

#[allow(clippy::cast_precision_loss)]
pub fn derive_stats(
    previous: Option<&ContainerStatsSample>,
    current: &ContainerStatsSample,
) -> ContainerStatsView {
    let interval = previous.and_then(|previous| {
        let elapsed = current.read_at?.checked_sub(previous.read_at?)?;
        (!elapsed.is_zero() && elapsed <= MAX_AGE).then_some((previous, elapsed.as_secs_f64()))
    });
    let rate = |counter: fn(&ContainerStatsSample) -> Option<u64>| {
        let (previous, seconds) = interval?;
        Some(counter(current)?.checked_sub(counter(previous)?)? as f64 / seconds)
    };
    let cpu_percent = interval.and_then(|(previous, _)| {
        let cpu_delta = current.cpu_total?.checked_sub(previous.cpu_total?)?;
        let system_delta = current.system_cpu?.checked_sub(previous.system_cpu?)?;
        let cpus = current.online_cpus.filter(|count| *count > 0)?;
        (system_delta > 0)
            .then(|| (cpu_delta as f64 / system_delta as f64) * f64::from(cpus) * 100.0)
    });
    ContainerStatsView {
        at: current.read_at.unwrap_or_default(),
        cpu_percent,
        memory_usage: current.memory_usage,
        memory_limit: current.memory_limit,
        network_rx: current.network_rx,
        network_tx: current.network_tx,
        block_read: current.block_read,
        block_write: current.block_write,
        rx_per_second: rate(|s| s.network_rx),
        tx_per_second: rate(|s| s.network_tx),
        read_per_second: rate(|s| s.block_read),
        write_per_second: rate(|s| s.block_write),
    }
}

#[cfg(test)]
mod tests {
    use super::{ContainerStatsSample, StatsHistory, derive_stats};
    use std::time::Duration;

    fn sample(seconds: u64, bytes: u64) -> ContainerStatsSample {
        ContainerStatsSample {
            read_at: Some(Duration::from_secs(seconds)),
            network_rx: Some(bytes),
            network_tx: Some(bytes),
            block_read: Some(bytes),
            block_write: Some(bytes),
            cpu_total: Some(50 * seconds),
            system_cpu: Some(100 * seconds),
            online_cpus: Some(4),
            memory_usage: Some(400),
            ..Default::default()
        }
    }

    #[test]
    fn rates_and_multicore_cpu_use_observed_intervals() {
        let first = sample(10, 52);
        let point = derive_stats(None, &first);
        assert_eq!(point.cpu_percent, None);
        assert_eq!(point.memory_usage, Some(400));
        assert_eq!(point.rx_per_second, None);
        let point = derive_stats(Some(&first), &sample(12, 2100));
        assert_eq!(point.cpu_percent, Some(200.0));
        assert_eq!(point.rx_per_second, Some(1024.0));
        assert_eq!(point.tx_per_second, Some(1024.0));
        assert_eq!(point.read_per_second, Some(1024.0));
        assert_eq!(point.write_per_second, Some(1024.0));
    }

    #[test]
    fn invalid_time_and_zero_system_delta_are_gaps() {
        let previous = sample(10, 1024);
        for at in [
            None,
            Some(Duration::from_secs(9)),
            Some(Duration::from_secs(10)),
        ] {
            let mut current = sample(12, 2048);
            current.read_at = at;
            let point = derive_stats(Some(&previous), &current);
            assert_eq!(point.rx_per_second, None);
            assert_eq!(point.cpu_percent, None);
        }
        let mut current = sample(12, 2048);
        current.system_cpu = previous.system_cpu;
        assert_eq!(derive_stats(Some(&previous), &current).cpu_percent, None);
        current.system_cpu = Some(1200);
        current.online_cpus = None;
        assert_eq!(derive_stats(Some(&previous), &current).cpu_percent, None);
    }

    #[test]
    fn resets_and_missing_counters_break_only_affected_series() {
        let mut history = StatsHistory::default();
        history.push(sample(10, 2000));
        let mut reset = sample(11, 100);
        reset.block_read = None;
        reset.network_tx = Some(2000);
        reset.cpu_total = Some(0);
        history.push(reset);
        let point = history.points().back().unwrap();
        assert_eq!(point.rx_per_second, None);
        assert_eq!(point.tx_per_second, Some(0.0));
        assert_eq!(point.read_per_second, None);
        assert_eq!(point.cpu_percent, None);
        history.push(sample(12, 150));
        let point = history.points().back().unwrap();
        assert_eq!(point.rx_per_second, Some(50.0));
        assert_eq!(point.read_per_second, None);
    }

    #[test]
    fn history_evicts_by_count_and_age() {
        let mut history = StatsHistory::default();
        for n in 0..=600 {
            let mut current = sample(0, n);
            current.read_at = Some(Duration::from_millis(n));
            history.push(current);
        }
        assert_eq!(history.points().len(), 600);
        assert_eq!(history.points()[0].at, Duration::from_millis(1));
        history.push(sample(301, 1000));
        assert_eq!(history.points().len(), 1);
        assert_eq!(history.points()[0].rx_per_second, None);
    }
}
