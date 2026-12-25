//! Clock abstraction for time-dependent operations
//!
//! This module provides a trait-based abstraction for accessing the current time,
//! which allows for dependency injection and testing of time-dependent logic.

use jiff::{tz::TimeZone, Timestamp, ZonedDateTime};

/// Trait for accessing the current time
///
/// This trait allows for dependency injection of time sources, making it possible
/// to test time-dependent logic with fixed or controlled time values.
///
/// # Examples
///
/// Using the system clock in production:
///
/// ```
/// use jiff::{tz::TimeZone, Timestamp};
/// use pi_inky_weather_epd::clock::{Clock, SystemClock};
///
/// let clock = SystemClock;
/// let now = clock.now_local(&TimeZone::get("Australia/Melbourne").unwrap());
/// assert!(now.timestamp() > Timestamp::UNIX_EPOCH);
/// ```
///
/// Using a fixed clock in tests:
///
/// ```
/// use jiff::{tz::TimeZone, Timestamp};
/// use pi_inky_weather_epd::clock::{Clock, FixedClock};
///
/// let fixed_time = "2025-10-09T22:00:00Z".parse::<Timestamp>().unwrap();
/// let clock = FixedClock::new(fixed_time);
/// let now = clock.now_local(&TimeZone::get("Australia/Melbourne").unwrap());
/// assert_eq!(now.timestamp(), fixed_time);
/// ```
pub trait Clock {
    /// Returns the current UTC time
    fn now_utc(&self) -> Timestamp;

    /// Returns the current time in the given display timezone
    /// (normally `settings.misc.timezone`)
    fn now_local(&self, tz: &TimeZone) -> ZonedDateTime {
        self.now_utc().to_zoned_datetime(tz.clone())
    }
}

/// System clock implementation that returns actual current time
///
/// This is the production implementation that should be used in normal application flow.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_utc(&self) -> Timestamp {
        Timestamp::now()
    }
}

/// Fixed clock implementation for testing
///
/// Returns a predetermined time, useful for testing time-dependent logic.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock {
    fixed_time: Timestamp,
}

impl FixedClock {
    /// Create a new fixed clock with the specified UTC time
    ///
    /// # Arguments
    ///
    /// * `fixed_time` - The UTC time to always return
    ///
    /// # Examples
    ///
    /// ```
    /// use jiff::Timestamp;
    /// use pi_inky_weather_epd::clock::{Clock, FixedClock};
    ///
    /// // Create a clock fixed at 10 PM UTC on Oct 9, 2025
    /// let fixed_time = "2025-10-09T22:00:00Z".parse::<Timestamp>().unwrap();
    /// let clock = FixedClock::new(fixed_time);
    /// assert_eq!(clock.now_utc(), fixed_time);
    /// ```
    pub fn new(fixed_time: Timestamp) -> Self {
        Self { fixed_time }
    }

    /// Create a fixed clock from an RFC3339 timestamp string
    ///
    /// # Arguments
    ///
    /// * `timestamp` - RFC3339 formatted timestamp (e.g., "2025-10-09T22:00:00Z")
    ///
    /// # Returns
    ///
    /// * `Ok(FixedClock)` if the timestamp is valid
    /// * `Err` if the timestamp cannot be parsed
    ///
    /// # Examples
    ///
    /// ```
    /// use pi_inky_weather_epd::clock::{Clock, FixedClock};
    ///
    /// let clock = FixedClock::from_rfc3339("2025-10-09T22:00:00Z").unwrap();
    /// assert_eq!(clock.now_utc().to_string(), "2025-10-09T22:00:00Z");
    /// ```
    pub fn from_rfc3339(timestamp: &str) -> Result<Self, jiff::Error> {
        Ok(Self {
            fixed_time: timestamp.parse()?,
        })
    }
}

impl Clock for FixedClock {
    fn now_utc(&self) -> Timestamp {
        self.fixed_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_system_clock_returns_real_time() {
        let clock = SystemClock;
        let now_local = clock.now_local(&TimeZone::get("Australia/Melbourne").unwrap());
        let now_utc = clock.now_utc();

        // Just verify they return something (can't test exact values)
        assert!(now_local.year() >= 2025);
        assert!(now_utc > "2025-01-01T00:00:00Z".parse().unwrap());
    }

    #[test]
    fn test_fixed_clock_returns_fixed_time() {
        let fixed_time = "2025-10-09T22:00:00Z".parse::<Timestamp>().unwrap();
        let clock = FixedClock::new(fixed_time);

        let now_utc = clock.now_utc();
        assert_eq!(now_utc, fixed_time);

        let now_local = clock.now_local(&TimeZone::get("Australia/Melbourne").unwrap());
        assert_eq!(now_local.year(), 2025);
        assert_eq!(now_local.month(), 10);
        // Day could be 9 or 10 depending on timezone (e.g., AEDT is UTC+11)
        assert!(now_local.day() == 9 || now_local.day() == 10);
        // Verify the times represent the same instant
        assert_eq!(now_local.timestamp(), fixed_time);
    }

    #[test]
    fn test_fixed_clock_from_rfc3339() {
        let clock = FixedClock::from_rfc3339("2025-10-09T22:00:00Z").unwrap();
        let now_utc = clock.now_utc();

        assert_eq!(now_utc.to_string(), "2025-10-09T22:00:00Z");
    }

    #[test]
    fn test_fixed_clock_multiple_calls_return_same_time() {
        let clock = FixedClock::from_rfc3339("2025-10-09T14:30:00Z").unwrap();

        let time1 = clock.now_utc();
        let time2 = clock.now_utc();
        let time3 = clock.now_utc();

        assert_eq!(time1, time2);
        assert_eq!(time2, time3);
    }
}
