use ollama_usage::{Error, Report, WindowKind};

/// The exit codes, listed in `--help`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Outcome {
    Ok = 0,
    AlertReached = 1,
    Partial = 2,
    Failed = 3,
    NoUsableKey = 4,
    Usage = 64,
}

impl Outcome {
    /// An alert outranks a partial report: it answers the question the caller
    /// asked.
    pub(crate) fn of(report: &Report, alert: Option<f64>) -> Self {
        if alert.is_some_and(|threshold| reached(report, threshold).next().is_some()) {
            Self::AlertReached
        } else if report.is_partial() {
            Self::Partial
        } else {
            Self::Ok
        }
    }

    pub(crate) fn of_error(error: &Error) -> Self {
        match error {
            Error::Auth(_) => Self::NoUsableKey,
            _ => Self::Failed,
        }
    }
}

/// Whether the balance was read and holds no window, as on a pay-as-you-go
/// account, so that an alert has nothing to check.
pub(crate) fn nothing_to_alert_on(report: &Report) -> bool {
    report.credits.is_some() && report.windows.iter().next().is_none()
}

/// The windows at or above `threshold` percent, with their usage.
pub(crate) fn reached(report: &Report, threshold: f64) -> impl Iterator<Item = (WindowKind, f64)> {
    report
        .windows
        .iter()
        .filter(move |(_, window)| window.used_pct >= threshold)
        .map(|(kind, window)| (kind, window.used_pct))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURRENT: &str = include_str!("../../../fixtures/reports/current.json");

    fn report() -> Report {
        serde_json::from_str(CURRENT).unwrap()
    }

    #[test]
    fn a_complete_report_is_ok() {
        assert_eq!(Outcome::of(&report(), None), Outcome::Ok);
    }

    #[test]
    fn the_alert_fires_at_the_threshold() {
        assert_eq!(Outcome::of(&report(), Some(12.5)), Outcome::AlertReached);
        assert_eq!(Outcome::of(&report(), Some(12.6)), Outcome::Ok);
    }

    #[test]
    fn only_the_windows_at_the_threshold_are_reached() {
        let reached: Vec<_> = reached(&report(), 12.5).collect();
        assert_eq!(reached, [(WindowKind::Monthly, 12.5)]);
        assert_eq!(super::reached(&report(), 13.0).count(), 0);
    }

    #[test]
    fn a_pay_as_you_go_account_has_nothing_to_alert_on() {
        let pay_as_you_go: Report =
            serde_json::from_str(include_str!("../../../fixtures/reports/pay_as_you_go.json"))
                .unwrap();
        assert!(nothing_to_alert_on(&pay_as_you_go));
        assert!(!nothing_to_alert_on(&report()));
        assert_eq!(Outcome::of(&pay_as_you_go, Some(0.0)), Outcome::Ok);
    }

    #[test]
    fn a_partial_report_is_reported_unless_the_alert_fired() {
        let mut partial = report();
        partial.warnings = serde_json::from_str(
            r#"[{"code":"usage_unavailable","message":"/api/usage: HTTP 503"}]"#,
        )
        .unwrap();
        assert_eq!(Outcome::of(&partial, None), Outcome::Partial);
        assert_eq!(Outcome::of(&partial, Some(10.0)), Outcome::AlertReached);
    }

    #[test]
    fn a_rejected_key_and_other_failures_have_their_own_codes() {
        assert_eq!(
            Outcome::of_error(&Error::Auth(String::new())),
            Outcome::NoUsableKey
        );
        assert_eq!(
            Outcome::of_error(&Error::RateLimited { retry_after: None }),
            Outcome::Failed
        );
    }
}
