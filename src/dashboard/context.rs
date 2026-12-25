use crate::{
    clock::Clock,
    configs::settings::DashboardSettings,
    constants::{not_available_icon_path, NOT_AVAILABLE},
    dashboard::chart::{GraphDataPath, HourlyForecastGraph},
    domain::models::{DailyForecast, HourlyForecast},
    errors::{DashboardError, Description},
    i18n::{format_localized_date, translate, weekday_short, Language, TranslationKey},
    logger,
    utils::{
        find_max_item_between_dates, measure_ink_x_extent, measure_label_to_number_gap_dx,
        measure_stacked_label_dx, total_between_dates, weekday_after_days,
    },
    weather::icons::{HumidityIconName, Icon, IconContext, SunPositionIconName, UVIndexIcon},
};
use jiff::{
    civil, tz::TimeZone, RoundMode, SignedDuration, Timestamp, TimestampRound, ToSpan, Unit,
    ZonedDateTime,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::chart::{generate_unified_precipitation_svg, CurveType, ElementVisibility, FontStyle};

// =============================================================================
// Stacked "Feels"/"Like" label: the line-2 offset and the following number's
// gap are computed via `utils::measure_stacked_label_dx` /
// `measure_label_to_number_gap_dx` (render + measure pixels), since SVG can't
// centre one line under another inside a single anchored `<text>`.
// =============================================================================

/// Font used for the "Feels"/"Like"-style two-line label, matching
/// `dashboard-template-*.svg`'s inherited root `font-family` and this
/// `<text>`'s own `font-size` — must stay in sync with the template.
const FEELS_LIKE_LABEL_FONT_FAMILY: &str = "Roboto, sans-serif";
const FEELS_LIKE_LABEL_FONT_SIZE: f32 = 18.0;
const FEELS_LIKE_LABEL_LINE_DY: f32 = 15.5;

/// Font/size for the big feels-like temperature number that follows the
/// "Feels"/"Like" label, matching `dashboard-template-*.svg`'s number tspan
/// — must stay in sync with the template.
const FEELS_LIKE_NUMBER_FONT_FAMILY: &str = "Roboto-Regular-Dashed";
const FEELS_LIKE_NUMBER_FONT_SIZE: f32 = 55.0;

/// Horizontal gap (SVG user units) between the label's ink and the number's
/// ink, held constant across languages. Chosen to sit closer than the gap
/// English's layout happened to produce before this was measured (~17px) —
/// tune this single constant to taste rather than per-language values.
const FEELS_LIKE_NUMBER_TARGET_GAP: f32 = 12.0;

/// Horizontal offset (`dx`) re-aligning the "Like" line under "Feels"'s
/// centre — see `utils::measure_stacked_label_dx` for how/why.
fn feels_like_label_dx(label_feels: &str, label_like: &str) -> f32 {
    measure_stacked_label_dx(
        label_feels,
        label_like,
        FEELS_LIKE_LABEL_FONT_FAMILY,
        FEELS_LIKE_LABEL_FONT_SIZE,
    )
}

/// Builds the `<tspan>` markup for the "Like" line and the dx nudge applied
/// to the feels-like number, both derived from the same label offset.
fn feels_like_tspan_and_number_dx(language: Language) -> (String, String) {
    let label_feels = translate(TranslationKey::Feels, language);
    let label_like = translate(TranslationKey::Like, language);
    let label_dx = feels_like_label_dx(label_feels, label_like);
    let label_like_tspan =
        format!(r#"<tspan dx="{label_dx}" dy="{FEELS_LIKE_LABEL_LINE_DY}">{label_like}</tspan>"#,);
    let feels_like_number_dx = measure_label_to_number_gap_dx(
        label_feels,
        label_like,
        label_dx,
        FEELS_LIKE_LABEL_LINE_DY,
        FEELS_LIKE_LABEL_FONT_FAMILY,
        FEELS_LIKE_LABEL_FONT_SIZE,
        FEELS_LIKE_NUMBER_FONT_FAMILY,
        FEELS_LIKE_NUMBER_FONT_SIZE,
        "16",
        FEELS_LIKE_NUMBER_TARGET_GAP,
    )
    .to_string();
    (label_like_tspan, feels_like_number_dx)
}

// ========================== END STACKED-LABEL LAYOUT ==========================

/// Big current-temperature `<text>` settings, matching
/// `dashboard-template-min.svg` — must stay in sync with the template.
const ACTUAL_TEMP_FONT_SIZE: f32 = 70.0;
const ACTUAL_TEMP_UNIT_FONT_SIZE: f32 = 33.0;
const ACTUAL_TEMP_UNIT_BASELINE_SHIFT: f32 = 27.0;
const ACTUAL_TEMP_UNIT_DX: f32 = -20.0;

/// Widest two-character reading (the 4's diagonal overhangs further than
/// any other leading digit); anything up to its width renders unscaled.
const ACTUAL_TEMP_REFERENCE: &str = "48";

/// Ink width of the current-temperature element for `value` and `unit`.
fn actual_temp_ink_width(value: &str, unit: &str) -> Option<u32> {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="400" height="120" font-family="Roboto, sans-serif">
            <text x="200" y="100" font-size="{ACTUAL_TEMP_FONT_SIZE}" text-anchor="middle">{value}<tspan baseline-shift="{ACTUAL_TEMP_UNIT_BASELINE_SHIFT}" dx="{ACTUAL_TEMP_UNIT_DX}" font-size="{ACTUAL_TEMP_UNIT_FONT_SIZE}">°{unit}</tspan></text>
        </svg>"#
    );
    let (min_x, max_x) = measure_ink_x_extent(&svg)?;
    Some(max_x - min_x + 1)
}

/// Scale for the current-temperature group that shrinks readings wider than
/// [`ACTUAL_TEMP_REFERENCE`] (e.g. "-12", "104") back to its width, so they
/// stay between the current-weather and day-2 icons. `1.0` otherwise.
fn actual_temp_scale(value: &str, unit: &str) -> f32 {
    let (Some(reference), Some(width)) = (
        actual_temp_ink_width(ACTUAL_TEMP_REFERENCE, unit),
        actual_temp_ink_width(value, unit),
    ) else {
        logger::warning(format!(
            "Failed to measure current temperature {value:?}°{unit}: render failed"
        ));
        return 1.0;
    };
    let scale = (reference as f32 / width as f32).min(1.0);
    (scale * 1000.0).floor() / 1000.0
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Context {
    // colours
    pub background_colour: String,
    pub text_colour: String,
    pub x_axis_colour: String,
    pub y_left_axis_colour: String,
    pub y_right_axis_colour: String,
    pub actual_temp_colour: String,
    pub feels_like_colour: String,
    pub rain_colour: String,
    pub snow_colour: String,
    // any weather element that is not graph
    pub max_uv_index: String,
    pub max_uv_index_font_style: String,
    pub max_gust_speed: String,
    pub max_gust_speed_font_style: String,
    pub max_relative_humidity: String,
    pub max_relative_humidity_font_style: String,
    pub total_rain_today: String,
    pub temp_unit: String,
    pub current_wind_speed_unit: String,
    pub current_hour_actual_temp: String,
    pub actual_temp_scale: f32,
    pub current_hour_weather_icon: String,
    pub current_hour_feels_like: String,
    pub current_hour_wind_speed: String,
    pub current_hour_wind_icon: String,
    pub current_hour_uv_index: String,
    pub current_hour_uv_index_icon: String,
    pub current_hour_relative_humidity: String,
    pub current_hour_relative_humidity_icon: String,
    pub current_day_date: String,
    pub label_feels: String,
    pub label_like_tspan: String,
    pub feels_like_number_dx: String,
    pub label_metric: String,
    pub label_now: String,
    pub label_max: String,
    pub current_hour_rain_amount: String,
    pub sunset_time: String,
    pub sunrise_time: String,
    pub sunset_icon: String,
    pub sunrise_icon: String,
    // these values might not be used
    pub graph_height: String,
    pub graph_width: String,
    // graph and curves
    pub actual_temp_curve_data: String,
    pub feel_like_curve_data: String,
    pub rain_curve_data: String,
    pub x_axis_path: String,
    pub x_axis_guideline_path: String,
    pub y_left_axis_path: String,
    pub x_labels: String,
    pub y_left_labels: String,
    pub y_right_axis_path: String,
    pub y_right_labels: String,
    pub tomorrow_marker: String,
    pub uv_gradient: String,
    // daily forecast
    pub day2_mintemp: String,
    pub day2_maxtemp: String,
    pub day2_icon: String,
    pub day2_name: String,
    pub day3_mintemp: String,
    pub day3_maxtemp: String,
    pub day3_icon: String,
    pub day3_name: String,
    pub day4_mintemp: String,
    pub day4_maxtemp: String,
    pub day4_icon: String,
    pub day4_name: String,
    pub day5_mintemp: String,
    pub day5_maxtemp: String,
    pub day5_icon: String,
    pub day5_name: String,
    pub day6_mintemp: String,
    pub day6_maxtemp: String,
    pub day6_icon: String,
    pub day6_name: String,
    pub day7_mintemp: String,
    pub day7_maxtemp: String,
    pub day7_icon: String,
    pub day7_name: String,
    // warning message
    pub diagnostic_message: String,
    pub diagnostic_visibility: String,
    // cascading diagnostic icons (SVG fragments for multiple stacked icons)
    pub diagnostic_icons_svg: String,
    // Debug information (displayed when debugging enabled)
    pub debug_info_visibility: String,
    pub debug_version: String,
    pub debug_provider: String,
    pub debug_location: String,
    pub debug_timezone: String,
}

impl Context {
    fn new(settings: &DashboardSettings, today: civil::Date) -> Self {
        let icon_ctx = IconContext::from_settings(settings, today);
        let not_available_icon_path = not_available_icon_path(settings)
            .to_string_lossy()
            .to_string();
        let colours = settings.colours.clone();
        let render_options = settings.render_options.clone();
        let language = render_options.language;
        let graph_height = "300".to_string();
        let graph_width = "600".to_string();
        let (label_like_tspan, feels_like_number_dx) = feels_like_tspan_and_number_dx(language);
        Self {
            background_colour: colours.background_colour.to_string(),
            text_colour: colours.text_colour.to_string(),
            x_axis_colour: colours.x_axis_colour.to_string(),
            y_left_axis_colour: colours.y_left_axis_colour.to_string(),
            y_right_axis_colour: colours.y_right_axis_colour.to_string(),
            actual_temp_colour: colours.actual_temp_colour.to_string(),
            feels_like_colour: colours.feels_like_colour.to_string(),
            rain_colour: colours.rain_colour.to_string(),
            snow_colour: colours.snow_colour.to_string(),
            max_uv_index: NOT_AVAILABLE.to_string(),
            max_uv_index_font_style: FontStyle::Normal.to_string(),
            max_gust_speed: NOT_AVAILABLE.to_string(),
            max_gust_speed_font_style: FontStyle::Normal.to_string(),
            max_relative_humidity: NOT_AVAILABLE.to_string(),
            max_relative_humidity_font_style: FontStyle::Normal.to_string(),
            total_rain_today: NOT_AVAILABLE.to_string(),
            temp_unit: render_options.temp_unit.to_string(),
            current_wind_speed_unit: render_options.wind_speed_unit.to_string(),
            current_hour_actual_temp: NOT_AVAILABLE.to_string(),
            actual_temp_scale: actual_temp_scale(
                NOT_AVAILABLE,
                &render_options.temp_unit.to_string(),
            ),
            current_hour_weather_icon: not_available_icon_path.clone(),
            current_hour_feels_like: NOT_AVAILABLE.to_string(),
            current_hour_wind_speed: NOT_AVAILABLE.to_string(),
            current_hour_wind_icon: not_available_icon_path.clone(),
            current_hour_uv_index: NOT_AVAILABLE.to_string(),
            current_hour_uv_index_icon: not_available_icon_path.clone(),
            current_hour_relative_humidity: NOT_AVAILABLE.to_string(),
            current_hour_relative_humidity_icon: not_available_icon_path.clone(),
            current_day_date: NOT_AVAILABLE.to_string(),
            label_feels: translate(TranslationKey::Feels, language).to_string(),
            label_like_tspan,
            feels_like_number_dx,
            label_metric: translate(TranslationKey::Metric, language).to_string(),
            label_now: translate(TranslationKey::Now, language).to_string(),
            label_max: translate(TranslationKey::Max, language).to_string(),
            current_hour_rain_amount: NOT_AVAILABLE.to_string(),
            sunrise_time: NOT_AVAILABLE.to_string(),
            sunset_time: NOT_AVAILABLE.to_string(),
            sunset_icon: SunPositionIconName::Sunset.icon_path(&icon_ctx),
            sunrise_icon: SunPositionIconName::Sunrise.icon_path(&icon_ctx),
            graph_height,
            graph_width,
            actual_temp_curve_data: String::new(),
            feel_like_curve_data: String::new(),
            rain_curve_data: String::new(),
            x_axis_path: String::new(),
            x_axis_guideline_path: String::new(),
            y_left_axis_path: String::new(),
            x_labels: String::new(),
            y_left_labels: String::new(),
            y_right_axis_path: String::new(),
            y_right_labels: String::new(),
            tomorrow_marker: String::new(),
            uv_gradient: String::new(),
            day2_mintemp: NOT_AVAILABLE.to_string(),
            day2_maxtemp: NOT_AVAILABLE.to_string(),
            day2_icon: not_available_icon_path.clone(),
            day2_name: NOT_AVAILABLE.to_string(),
            day3_mintemp: NOT_AVAILABLE.to_string(),
            day3_maxtemp: NOT_AVAILABLE.to_string(),
            day3_icon: not_available_icon_path.clone(),
            day3_name: NOT_AVAILABLE.to_string(),
            day4_mintemp: NOT_AVAILABLE.to_string(),
            day4_maxtemp: NOT_AVAILABLE.to_string(),
            day4_icon: not_available_icon_path.clone(),
            day4_name: NOT_AVAILABLE.to_string(),
            day5_mintemp: NOT_AVAILABLE.to_string(),
            day5_maxtemp: NOT_AVAILABLE.to_string(),
            day5_icon: not_available_icon_path.clone(),
            day5_name: NOT_AVAILABLE.to_string(),
            day6_mintemp: NOT_AVAILABLE.to_string(),
            day6_maxtemp: NOT_AVAILABLE.to_string(),
            day6_icon: not_available_icon_path.clone(),
            day6_name: NOT_AVAILABLE.to_string(),
            day7_mintemp: NOT_AVAILABLE.to_string(),
            day7_maxtemp: NOT_AVAILABLE.to_string(),
            day7_icon: not_available_icon_path.clone(),
            day7_name: NOT_AVAILABLE.to_string(),
            diagnostic_message: NOT_AVAILABLE.to_string(),
            diagnostic_visibility: ElementVisibility::Hidden.to_string(),
            diagnostic_icons_svg: String::new(),
            debug_version: String::new(),
            debug_info_visibility: ElementVisibility::Hidden.to_string(),
            debug_provider: String::new(),
            debug_location: String::new(),
            debug_timezone: String::new(),
        }
    }
}

/// Picks which of "today"'s and "tomorrow"'s max value governs the table
/// display, treating "no data in that window" as absent rather than a
/// fallback zero. Mirrors the pre-existing tie-breaking rule (ties, and
/// today having no data, both favor tomorrow — shown in italics).
///
/// Returns `(value, is_from_tomorrow)`, or `None` if neither window has data.
fn pick_today_or_tomorrow_max<V: PartialOrd>(
    today: Option<V>,
    tomorrow: Option<V>,
) -> Option<(V, bool)> {
    match (today, tomorrow) {
        (Some(t), Some(tm)) if t > tm => Some((t, false)),
        (Some(_), Some(tm)) => Some((tm, true)),
        (Some(t), None) => Some((t, false)),
        (None, Some(tm)) => Some((tm, true)),
        (None, None) => None,
    }
}

pub struct ContextBuilder<'a> {
    settings: &'a DashboardSettings,
    icon_ctx: IconContext<'a>,
    pub context: Context,
    diagnostics: Vec<DashboardError>,
}

impl<'a> ContextBuilder<'a> {
    pub fn new(settings: &'a DashboardSettings, clock: &dyn Clock) -> Self {
        let today = clock.now_local(&settings.misc.timezone).date();
        let icon_ctx = IconContext::from_settings(settings, today);
        let mut context = Context::new(settings, today);

        if settings.dev.enable_debug_logs {
            context.debug_info_visibility = ElementVisibility::Visible.to_string();
            context.debug_version = format!("v{}", env!("CARGO_PKG_VERSION"));

            context.debug_provider = settings.api.provider.to_string();

            // Location with reduced precision for privacy (1 decimal place ≈ 11km accuracy)
            let lat = settings.api.latitude.into_inner();
            let lon = settings.api.longitude.into_inner();
            context.debug_location = format!("{:.1}, {:.1}", lat, lon);

            // Timezone offset (e.g., "+11:00" or "-05:00")
            let now = clock.now_local(&settings.misc.timezone);
            context.debug_timezone = now.strftime("%z").to_string();
        }

        Self {
            settings,
            icon_ctx,
            context,
            diagnostics: Vec::new(),
        }
    }

    /// Updates the warning display fields based on the highest priority diagnostic.
    /// Called internally after adding diagnostics.
    fn update_warning_display(&mut self) {
        if let Some(highest_priority_error) = self.diagnostics.iter().max_by_key(|e| e.priority()) {
            // Show message for highest priority error only
            self.context.diagnostic_message =
                highest_priority_error.short_description().to_string();
            self.context.diagnostic_visibility = ElementVisibility::Visible.to_string();

            // Generate cascading icons SVG for all diagnostics (sorted by priority)
            self.context.diagnostic_icons_svg = self.generate_cascading_icons_svg();
        } else {
            // No diagnostics - hide warning
            self.context.diagnostic_visibility = ElementVisibility::Hidden.to_string();
            self.context.diagnostic_icons_svg = String::new();
        }
    }

    /// Generates SVG fragments for cascading diagnostic icons.
    /// Icons are stacked diagonally with offset, sorted by priority (high to low).
    /// Highest priority appears at front (lowest x, lowest y), lowest priority at back.
    fn generate_cascading_icons_svg(&self) -> String {
        let mut sorted_diagnostics = self.diagnostics.clone();
        sorted_diagnostics.sort_by_key(|e| std::cmp::Reverse(e.priority())); // High to low

        let icon_size = 74;
        let x_start = 63; // Starting X position for highest priority
        let y_start = -10; // Starting Y position for highest priority
        let x_offset = -5; // Move each subsequent icon left (creates depth)
        let y_offset = -3; // Move each subsequent icon up (creates depth)

        // Reverse order so lowest priority renders first (appears in back)
        sorted_diagnostics
            .iter()
            .enumerate()
            .rev()
            .map(|(index, error)| {
                let x_pos = x_start + (index as i32 * x_offset);
                let y_pos = y_start + (index as i32 * y_offset);
                format!(
                    r#"<image x="{x_pos}" y="{y_pos}" width="{icon_size}" height="{icon_size}" href="{}"/>"#,
                    error.icon_path(&self.icon_ctx)
                )
            })
            .collect::<Vec<String>>()
            .join("\n        ")
    }

    /// Defines the 7-day forecast window starting from today.
    /// Returns a vector of civil::Date representing [today, today+1, ..., today+6]
    fn define_daily_forecast_window(today: civil::Date) -> Vec<civil::Date> {
        (0..7).map(|offset| today + offset.days()).collect()
    }

    /// Builds a HashMap mapping civil::Date to DailyForecast references.
    /// Skips forecasts with None dates.
    fn build_date_to_forecast_map(
        daily_forecast_data: &[DailyForecast],
    ) -> HashMap<civil::Date, &DailyForecast> {
        daily_forecast_data
            .iter()
            .filter_map(|forecast| {
                // Date is already civil::Date - no conversion needed
                forecast.date.map(|date| (date, forecast))
            })
            .collect()
    }

    /// Assigns daily forecast data to the appropriate context fields.
    /// Handles missing data by setting "N/A" defaults.
    fn assign_day_data(&mut self, day_index: i32, forecast: Option<&DailyForecast>) {
        let min_temp_value = forecast
            .and_then(|f| f.temp_min)
            .map_or(NOT_AVAILABLE.to_string(), |temp| temp.to_string());
        let max_temp_value = forecast
            .and_then(|f| f.temp_max)
            .map_or(NOT_AVAILABLE.to_string(), |temp| temp.to_string());
        let icon_value = forecast.map_or_else(
            || {
                not_available_icon_path(self.settings)
                    .to_string_lossy()
                    .to_string()
            },
            |f| f.icon_path(&self.icon_ctx),
        );

        match day_index {
            0 => {
                // Day 0 (today) - show sunrise/sunset times
                if let Some(forecast) = forecast {
                    if let Some(ref astro) = forecast.astronomical {
                        // Sunrise/sunset are civil::DateTime (already in local time)
                        // Format directly without timezone conversion
                        self.context.sunrise_time = astro
                            .sunrise_time
                            .map(|dt| dt.strftime("%H:%M").to_string())
                            .unwrap_or_else(|| NOT_AVAILABLE.to_string());
                        self.context.sunset_time = astro
                            .sunset_time
                            .map(|dt| dt.strftime("%H:%M").to_string())
                            .unwrap_or_else(|| NOT_AVAILABLE.to_string());
                    }
                }
            }
            1 => {
                self.context.day2_mintemp = min_temp_value;
                self.context.day2_maxtemp = max_temp_value;
                self.context.day2_icon = icon_value;
            }
            2 => {
                self.context.day3_mintemp = min_temp_value;
                self.context.day3_maxtemp = max_temp_value;
                self.context.day3_icon = icon_value;
            }
            3 => {
                self.context.day4_mintemp = min_temp_value;
                self.context.day4_maxtemp = max_temp_value;
                self.context.day4_icon = icon_value;
            }
            4 => {
                self.context.day5_mintemp = min_temp_value;
                self.context.day5_maxtemp = max_temp_value;
                self.context.day5_icon = icon_value;
            }
            5 => {
                self.context.day6_mintemp = min_temp_value;
                self.context.day6_maxtemp = max_temp_value;
                self.context.day6_icon = icon_value;
            }
            6 => {
                self.context.day7_mintemp = min_temp_value;
                self.context.day7_maxtemp = max_temp_value;
                self.context.day7_icon = icon_value;
            }
            _ => {}
        }
    }

    pub fn with_daily_forecast_data(
        &mut self,
        daily_forecast_data: Vec<DailyForecast>,
        clock: &dyn Clock,
    ) -> &mut Self {
        // Get today's local date for comparison
        let today_local_date = clock.now_local(&self.settings.misc.timezone).date();

        logger::detail(format!(
            "Processing daily forecast starting from: {today_local_date}"
        ));

        // Pre-populate day names from local calendar (tomorrow through +6 days)
        self.initialize_day_names(&clock.now_local(&self.settings.misc.timezone));

        // Define the 7-day forecast window (today through +6 days)
        let forecast_window = Self::define_daily_forecast_window(today_local_date);

        let forecast_map = Self::build_date_to_forecast_map(&daily_forecast_data);

        // Track how many days are missing
        let mut missing_days_count = 0;

        // Iterate over expected window dates and map to forecasts
        for (day_index, expected_date) in forecast_window.iter().enumerate() {
            let forecast = forecast_map.get(expected_date);

            if forecast.is_none() {
                missing_days_count += 1;
                logger::warning(format!(
                    "Missing daily forecast for date: {} (day_index: {})",
                    expected_date, day_index
                ));
            }

            let day_name = match day_index {
                0 => "Today",
                1 => &self.context.day2_name,
                2 => &self.context.day3_name,
                3 => &self.context.day4_name,
                4 => &self.context.day5_name,
                5 => &self.context.day6_name,
                6 => &self.context.day7_name,
                _ => "Unknown",
            };

            if let Some(day) = forecast {
                let min_temp = day
                    .temp_min
                    .map_or(NOT_AVAILABLE.to_string(), |t| t.to_string());
                let max_temp = day
                    .temp_max
                    .map_or(NOT_AVAILABLE.to_string(), |t| t.to_string());
                logger::detail(format!(
                    "{day_name} ({expected_date}) - Max {max_temp}°, Min {min_temp}°"
                ));
            } else {
                logger::detail(format!("{day_name} ({expected_date}) - No data available"));
            }

            // Assign data (handles missing data with "N/A" defaults)
            self.assign_day_data(day_index as i32, forecast.copied());
        }

        // Raise single IncompleteData error if any days are missing
        if missing_days_count > 0 {
            let details = format!(
                "Missing {} day(s) of daily forecast data, using incomplete data",
                missing_days_count
            );
            self.with_validation_error(DashboardError::IncompleteData { details })
        } else {
            self
        }
    }

    fn initialize_day_names(&mut self, local_midnight_time: &ZonedDateTime) {
        let language = self.settings.render_options.language;

        // Pre-fill day names based on local calendar (independent of forecast data)
        self.context.day2_name =
            weekday_short(weekday_after_days(local_midnight_time, 1), language).to_string();
        self.context.day3_name =
            weekday_short(weekday_after_days(local_midnight_time, 2), language).to_string();
        self.context.day4_name =
            weekday_short(weekday_after_days(local_midnight_time, 3), language).to_string();
        self.context.day5_name =
            weekday_short(weekday_after_days(local_midnight_time, 4), language).to_string();
        self.context.day6_name =
            weekday_short(weekday_after_days(local_midnight_time, 5), language).to_string();
        self.context.day7_name =
            weekday_short(weekday_after_days(local_midnight_time, 6), language).to_string();
    }

    // Extrusion Pattern: force everything through one function until it resembles spaghetti
    pub fn with_hourly_forecast_data(
        &mut self,
        hourly_forecast_data: Vec<HourlyForecast>,
        clock: &dyn Clock,
    ) -> &mut Self {
        let (utc_forecast_window_start, utc_forecast_window_end) = match Self::find_forecast_window(
            &hourly_forecast_data,
            clock,
        ) {
            Some((start, end)) => (start, end),
            None => {
                return self.with_validation_error(DashboardError::IncompleteData {
                        details: "No hourly forecast data available, Could Not find a date later than the current date".to_string(),
                    });
            }
        };

        logger::detail(format!(
            "24h UTC forecast window: {} to {}",
            utc_forecast_window_start.strftime("%Y-%m-%d %H:%M"),
            utc_forecast_window_end.strftime("%Y-%m-%d %H:%M")
        ));

        let local_forecast_window_start: ZonedDateTime =
            utc_forecast_window_start.to_zoned_datetime(self.settings.misc.timezone.clone());
        let local_forecast_window_end: ZonedDateTime =
            utc_forecast_window_end.to_zoned_datetime(self.settings.misc.timezone.clone());
        let day_end = local_forecast_window_start
            .tomorrow()
            .and_then(|tomorrow| tomorrow.start_of_day())
            .expect("the forecast window is far from jiff's date limits")
            // A 25-hour day can end after the 24-hour window does.
            .min(local_forecast_window_end.clone());

        logger::detail(format!(
            "Local forecast window: {} to {}",
            local_forecast_window_start.strftime("%Y-%m-%d %H:%M %Z"),
            local_forecast_window_end.strftime("%Y-%m-%d %H:%M %Z")
        ));

        // println!("Day end: {:?}", day_end);

        let mut graph = HourlyForecastGraph {
            x_axis_always_at_min: self.settings.render_options.x_axis_always_at_min,
            text_colour: self.settings.colours.text_colour.to_string(),
            background_colour: self.settings.colours.background_colour.to_string(),
            tz: self.settings.misc.timezone.clone(),
            language: self.settings.render_options.language,
            hour_format: self.settings.render_options.hour_format,
            ..Default::default()
        };

        Self::populate_graph_data(
            self,
            &hourly_forecast_data,
            utc_forecast_window_start,
            utc_forecast_window_end,
            &mut graph,
            clock,
        );

        let svg_result = graph.draw_graph().unwrap();
        let (temp_curve_data, feel_like_curve_data, rain_curve_data) = Self::extract_curve_data(
            &svg_result,
            &self.context.rain_colour,
            &self.context.snow_colour,
            graph.height,
            self.settings
                .render_options
                .precipitation_opacity_min
                .into_inner(),
            self.settings
                .render_options
                .precipitation_opacity_max
                .into_inner(),
        );
        self.context.graph_height = graph.height.to_string();
        self.context.graph_width = graph.width.to_string();
        self.context.actual_temp_curve_data = temp_curve_data;
        self.context.feel_like_curve_data = feel_like_curve_data;
        self.context.rain_curve_data = rain_curve_data;

        let axis_data_path = graph.create_axis_with_labels(&local_forecast_window_start, clock);

        self.context.x_axis_path = axis_data_path.x_axis_path;
        self.context.y_left_axis_path = axis_data_path.y_left_axis_path;
        self.context.x_labels = axis_data_path.x_labels;
        self.context.y_left_labels = axis_data_path.y_left_labels;
        self.context.y_right_axis_path = axis_data_path.y_right_axis_path;
        self.context.y_right_labels = axis_data_path.y_right_labels;
        self.context.x_axis_guideline_path = axis_data_path.x_axis_guideline_path;
        self.context.tomorrow_marker = axis_data_path.tomorrow_marker;

        self.context.uv_gradient = graph.draw_uv_gradient_over_time();

        Self::set_max_values_for_table(
            self,
            &hourly_forecast_data,
            &local_forecast_window_start,
            &day_end,
            &local_forecast_window_end,
        );

        self.context.total_rain_today = (total_between_dates(
            &hourly_forecast_data,
            &utc_forecast_window_start,
            &utc_forecast_window_end,
            |item: &HourlyForecast| item.precipitation.amount(),
            |item| item.time,
        ))
        .to_string();

        self
    }

    fn find_forecast_window(
        hourly_forecast_data: &[HourlyForecast],
        clock: &dyn Clock,
    ) -> Option<(Timestamp, Timestamp)> {
        let utc_date = |time: Timestamp| time.to_zoned_datetime(TimeZone::UTC).date();
        let current_date = clock
            .now_utc()
            .round(
                TimestampRound::new()
                    .smallest(Unit::Hour)
                    .mode(RoundMode::Floor),
            )
            .expect("rounding down to the hour stays within jiff's range");
        let today_utc_date = utc_date(current_date);

        logger::detail(format!(
            "Current hour (UTC): {} (date: {})",
            current_date.strftime("%Y-%m-%d %H:%M"),
            today_utc_date
        ));

        let first_date = hourly_forecast_data.iter().find_map(|forecast| {
            if forecast.time >= current_date {
                Some(forecast.time)
            } else {
                None
            }
        });

        if let Some(forecast_window_start) = first_date {
            // Validate that the first forecast is actually from today (not tomorrow)
            let forecast_date = utc_date(forecast_window_start);
            if forecast_date != today_utc_date {
                logger::warning(format!(
                    "First available forecast is from {} but expected {}",
                    forecast_date, today_utc_date
                ));
                return None;
            }

            let forecast_window_end = forecast_window_start + SignedDuration::from_hours(24);
            Some((forecast_window_start, forecast_window_end))
        } else {
            None
        }
    }

    fn extract_curve_data(
        svg_result: &[GraphDataPath],
        rain_colour: &str,
        snow_colour: &str,
        graph_height: f32,
        opacity_min: f32,
        opacity_max: f32,
    ) -> (String, String, String) {
        svg_result.iter().fold(
            (String::new(), String::new(), String::new()),
            |(mut temp_acc, mut feel_like_acc, mut rain_acc), path| {
                match path {
                    GraphDataPath::Temp(data) => temp_acc.push_str(data),
                    GraphDataPath::TempFeelLike(data) => feel_like_acc.push_str(data),
                    GraphDataPath::Precipitation(blocks) => {
                        rain_acc.push_str(&generate_unified_precipitation_svg(
                            blocks,
                            rain_colour,
                            snow_colour,
                            graph_height,
                            opacity_min,
                            opacity_max,
                        ));
                    }
                }
                (temp_acc, feel_like_acc, rain_acc)
            },
        )
    }

    fn populate_graph_data(
        &mut self,
        hourly_forecast_data: &[HourlyForecast],
        forecast_window_start: Timestamp,
        forecast_window_end: Timestamp,
        graph: &mut HourlyForecastGraph,
        clock: &dyn Clock,
    ) {
        let mut x = 0;
        hourly_forecast_data
            .iter()
            .filter(|forecast| {
                forecast.time >= forecast_window_start && forecast.time < forecast_window_end
            })
            .for_each(|forecast| {
                if x == 0 {
                    self.with_current_hour_data(forecast, clock);
                    self.populate_current_hour_table(forecast)
                } else if x >= 24 {
                    logger::warning(
                        "More than 24 hours of hourly forecast data, this should not happen",
                    );
                    return;
                }
                // we won't push the actual hour right now
                // we can calculate it later
                // we push this index to make scaling graph easier
                for curve_type in &mut graph.curves.iter_mut() {
                    match curve_type {
                        CurveType::ActualTemp(curve) => {
                            curve.add_point(x as f32, *forecast.temperature)
                        }
                        CurveType::TempFeelLike(curve) => {
                            curve.add_point(x as f32, *forecast.apparent_temperature)
                        }
                        CurveType::PrecipitationChance(curve) => curve.add_point(
                            x as f32,
                            forecast.precipitation.chance.unwrap_or(0) as f32,
                            forecast.precipitation.is_primarily_snow(),
                        ),
                    }
                }
                graph.uv_data[x] = forecast.uv_index;

                let chance = forecast.precipitation.chance.unwrap_or(0);
                let precip_mm = forecast.precipitation.amount();
                let is_snow = forecast.precipitation.is_primarily_snow();
                let pattern = HourlyForecastGraph::select_precipitation_pattern(is_snow);
                logger::debug(format!(
                    "h{:02}: temp={:>5.1}° feels={:>5.1}° precip={:>3}% {:>5.2}mm  uv={:>2}  snow={:<5}  → {}",
                    x,
                    *forecast.temperature,
                    *forecast.apparent_temperature,
                    chance,
                    precip_mm,
                    forecast.uv_index,
                    is_snow,
                    pattern,
                ));

                x += 1;
            });
    }

    fn with_current_hour_data(
        &mut self,
        current_hour: &HourlyForecast,
        clock: &dyn Clock,
    ) -> &mut Self {
        self.context.current_hour_actual_temp = current_hour.temperature.to_string();
        self.context.actual_temp_scale = actual_temp_scale(
            &self.context.current_hour_actual_temp,
            &self.context.temp_unit,
        );
        self.context.current_hour_weather_icon = current_hour.icon_path(&self.icon_ctx);
        self.context.current_hour_feels_like = current_hour.apparent_temperature.to_string();
        self.context.current_day_date = format_localized_date(
            &clock.now_local(&self.settings.misc.timezone),
            self.settings.render_options.effective_date_format(),
            self.settings.render_options.language,
        )
        .unwrap_or_else(|e| {
            logger::warning(format!("Failed to format the header date: {e}"));
            NOT_AVAILABLE.to_string()
        });
        self.context.current_hour_rain_amount = current_hour.precipitation.amount().to_string();

        self
    }

    fn populate_current_hour_table(&mut self, current_hour: &HourlyForecast) {
        self.context.current_hour_wind_speed = current_hour
            .wind
            .speed_in_unit(
                self.settings.render_options.use_gust_instead_of_wind,
                self.settings.render_options.wind_speed_unit,
            )
            .to_string();
        self.context.current_hour_wind_icon = current_hour
            .wind_icon(&self.icon_ctx)
            .icon_path(&self.icon_ctx);
        self.context.current_hour_uv_index = current_hour.uv_index.to_string();
        self.context.current_hour_uv_index_icon =
            UVIndexIcon::from(current_hour.uv_index).icon_path(&self.icon_ctx);
        self.context.current_hour_relative_humidity = current_hour
            .relative_humidity
            .map_or_else(|| NOT_AVAILABLE.to_string(), |v| v.to_string());
        // Icon always renders a best-effort value, even when the reading itself
        // is unavailable — matches weather_code's None fallback, and keeps this
        // consistent with uv_index/wind, whose icons are never Option-gated.
        self.context.current_hour_relative_humidity_icon =
            HumidityIconName::from(current_hour.relative_humidity.unwrap_or_default())
                .icon_path(&self.icon_ctx);
    }

    fn set_max_values_for_table(
        &mut self,
        hourly_forecast_data: &[HourlyForecast],
        forecast_window_start: &ZonedDateTime,
        day_end: &ZonedDateTime,
        forecast_window_end: &ZonedDateTime,
    ) {
        logger::detail("Calculating Max24h values for table");
        let today_duration = day_end.duration_since(forecast_window_start).as_hours();
        logger::detail(format!(
            "Today's graph slice: {} to {} ({} hours)",
            forecast_window_start.strftime("%H:%M"),
            day_end.strftime("%H:%M"),
            today_duration
        ));

        let tomorrow_duration = forecast_window_end.duration_since(day_end).as_hours();
        logger::detail(format!(
            "Tomorrow's graph slice: {} to {} ({} hours)",
            day_end.strftime("%H:%M"),
            forecast_window_end.strftime("%H:%M"),
            tomorrow_duration
        ));

        macro_rules! max_in_today_and_tomorrow {
            ($get_value:expr) => {{
                let get_time = |item: &HourlyForecast| item.time;
                let max_today = find_max_item_between_dates(
                    hourly_forecast_data,
                    &forecast_window_start.timestamp(),
                    &day_end.timestamp(),
                    $get_value,
                    get_time,
                );
                let max_tomorrow = find_max_item_between_dates(
                    hourly_forecast_data,
                    &day_end.timestamp(),
                    &forecast_window_end.timestamp(),
                    $get_value,
                    get_time,
                );
                (max_today, max_tomorrow)
            }};
        }

        let (max_wind_today, max_wind_tomorrow) = max_in_today_and_tomorrow!(|item| item
            .wind
            .speed(self.settings.render_options.use_gust_instead_of_wind));

        match pick_today_or_tomorrow_max(max_wind_today, max_wind_tomorrow) {
            Some((value, is_tomorrow)) => {
                let converted = crate::domain::models::Wind::convert_speed(
                    value,
                    self.settings.render_options.wind_speed_unit,
                );
                self.context.max_gust_speed = converted.to_string();
                if is_tomorrow {
                    self.context.max_gust_speed_font_style = FontStyle::Italic.to_string();
                }
            }
            None => self.context.max_gust_speed = NOT_AVAILABLE.to_string(),
        }

        let (max_uv_index_today, max_uv_index_tomorrow) =
            max_in_today_and_tomorrow!(|item| item.uv_index);

        match pick_today_or_tomorrow_max(max_uv_index_today, max_uv_index_tomorrow) {
            Some((value, is_tomorrow)) => {
                self.context.max_uv_index = value.to_string();
                if is_tomorrow {
                    self.context.max_uv_index_font_style = FontStyle::Italic.to_string();
                }
            }
            None => self.context.max_uv_index = NOT_AVAILABLE.to_string(),
        }

        let (max_relative_humidity_today, max_relative_humidity_tomorrow) =
            max_in_today_and_tomorrow!(|item| item.relative_humidity);

        let picked =
            pick_today_or_tomorrow_max(max_relative_humidity_today, max_relative_humidity_tomorrow)
                .and_then(|(value, is_tomorrow)| value.map(|v| (v, is_tomorrow)));

        match picked {
            Some((value, is_tomorrow)) => {
                self.context.max_relative_humidity = value.to_string();
                if is_tomorrow {
                    self.context.max_relative_humidity_font_style = FontStyle::Italic.to_string();
                }
            }
            None => self.context.max_relative_humidity = NOT_AVAILABLE.to_string(),
        }
    }

    /// Sets a validation error detected internally during context building.
    ///
    /// This method is used when data validation fails (e.g., incomplete forecast data).
    /// It logs the error to stderr, adds it to the diagnostics collection, and updates
    /// the warning display to show the highest priority error.
    ///
    /// Use this for internal validation errors. For external API warnings, use `with_warning`.
    pub fn with_validation_error(&mut self, error: DashboardError) -> &mut Self {
        logger::error(error.long_description());
        self.diagnostics.push(error);
        self.update_warning_display();
        self
    }

    /// Sets a warning message propagated from external sources (e.g., API issues).
    ///
    /// This method is used when external dependencies have issues but fallback data is available
    /// (e.g., using stale cached data because API is unreachable).
    ///
    /// Unlike `with_validation_error`, this does NOT log to stderr because the caller
    /// is expected to have already logged the warning.
    ///
    /// Adds the warning to the diagnostics collection and updates the display to show
    /// the highest priority diagnostic.
    pub fn with_warning(&mut self, warning: DashboardError) -> &mut Self {
        self.diagnostics.push(warning);
        self.update_warning_display();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::FixedClock;
    use crate::domain::models::{Astronomical, Temperature};

    mod layout_tests {
        use super::*;
        use crate::configs::settings::TemperatureUnit;
        use strum::IntoEnumIterator;
        use tinytemplate::{format_unescaped, TinyTemplate};

        const TEMPLATE: &str = include_str!("../../dashboard-template-min.svg");

        /// Leftmost ink x the block may reach: 5px past the widest current
        /// case (French "104", x=135), fencing it off from the current-weather
        /// icon's artwork above-left of the label.
        const FEELS_LIKE_MIN_LEFT_X: u32 = 130;

        /// Numeric value of attribute `name` in the tag starting at `tag_start`.
        fn attr_value(tag_start: &str, name: &str) -> f32 {
            let tag = &tag_start[..tag_start.find('>').unwrap()];
            let key = format!(r#" {name}=""#);
            let value_start = tag.find(&key).unwrap() + key.len();
            let value_len = tag[value_start..].find('"').unwrap();
            tag[value_start..value_start + value_len].parse().unwrap()
        }

        /// Left edge of the day-2 forecast icon: its column `<svg x>` plus
        /// the icon `<image x>`, read from the template.
        fn day2_icon_left_x() -> u32 {
            let icon = TEMPLATE
                .find(r#"href="{day2_icon}""#)
                .expect("day-2 icon not found in template");
            let image_start = TEMPLATE[..icon].rfind("<image").unwrap();
            let column_start = TEMPLATE[..image_start].rfind("<svg").unwrap();
            (attr_value(&TEMPLATE[column_start..], "x") + attr_value(&TEMPLATE[image_start..], "x"))
                as u32
        }

        /// Renders only the template element that contains `marker`, from its
        /// opening `open_tag` to the matching close, so tests track any change
        /// to the template's markup.
        fn render_template_element(context: &Context, marker: &str, open_tag: &str) -> String {
            let marker_at = TEMPLATE
                .find(marker)
                .unwrap_or_else(|| panic!("{marker} not found in template"));
            let start = TEMPLATE[..marker_at].rfind(open_tag).unwrap();
            let close = format!("</{}>", &open_tag[1..]);
            let end = start + TEMPLATE[start..].find(&close).unwrap() + close.len();
            let fragment = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="480" font-family="Roboto, sans-serif">{}</svg>"#,
                &TEMPLATE[start..end]
            );
            let mut tt = TinyTemplate::new();
            tt.set_default_formatter(&format_unescaped);
            tt.add_template("element", &fragment).unwrap();
            tt.render("element", context).unwrap()
        }

        fn render_feels_like_block(context: &Context) -> String {
            render_template_element(context, "{label_like_tspan}", "<text")
        }

        fn render_actual_temp(context: &Context) -> String {
            render_template_element(context, "{current_hour_actual_temp}", "<g")
        }

        fn context_with_unit(unit: TemperatureUnit) -> Context {
            let mut settings = DashboardSettings::load_test_config().unwrap();
            settings.render_options.temp_unit = unit;
            Context::new(&settings, civil::date(2025, 10, 25))
        }

        #[test]
        fn actual_temp_scale_is_one_for_two_character_readings() {
            for unit in ["C", "F"] {
                for value in (-9..=99).map(|t: i32| t.to_string()) {
                    assert_eq!(actual_temp_scale(&value, unit), 1.0, "{value}°{unit}");
                }
            }
        }

        #[test]
        fn actual_temp_scale_shrinks_wider_readings() {
            for unit in ["C", "F"] {
                for value in ["-12", "104", "-40"] {
                    let scale = actual_temp_scale(value, unit);
                    assert!(scale < 1.0, "{value}°{unit}: expected < 1.0, got {scale}");
                }
            }
        }

        #[test]
        fn actual_temp_stays_within_reference_extent() {
            for unit in [TemperatureUnit::C, TemperatureUnit::F] {
                let mut context = context_with_unit(unit);
                context.current_hour_actual_temp = ACTUAL_TEMP_REFERENCE.to_string();
                context.actual_temp_scale = 1.0;
                let (ref_left, ref_right) =
                    measure_ink_x_extent(&render_actual_temp(&context)).unwrap();
                for value in ["16", "-12", "104", "-40", NOT_AVAILABLE] {
                    context.current_hour_actual_temp = value.to_string();
                    context.actual_temp_scale = actual_temp_scale(value, &context.temp_unit);
                    let (left, right) = measure_ink_x_extent(&render_actual_temp(&context))
                        .expect("current temperature rendered no ink");
                    assert!(
                        left + 1 >= ref_left && right <= ref_right + 1,
                        "{value}°{unit}: ink spans {left}..={right} at scale {}, \
                         outside the {ACTUAL_TEMP_REFERENCE} extent {ref_left}..={ref_right}",
                        context.actual_temp_scale
                    );
                }
            }
        }

        #[test]
        fn feels_like_block_fits_between_icons_in_every_language() {
            let day2_icon_x = day2_icon_left_x();
            let today = civil::date(2025, 10, 25);
            for language in Language::iter() {
                let mut settings = DashboardSettings::load_test_config().unwrap();
                settings.render_options.language = language;
                let mut context = Context::new(&settings, today);
                // The dashed font's digits share one advance width, so these
                // cover every 2- and 3-character reading (e.g. 104°F).
                for value in ["16", "-12", "104"] {
                    context.current_hour_feels_like = value.to_string();
                    let (left, right) = measure_ink_x_extent(&render_feels_like_block(&context))
                        .expect("feels-like block rendered no ink");
                    assert!(
                        right < day2_icon_x,
                        "{language:?} {value}: feels-like ink reaches x={right}, \
                         overlapping the day-2 icon at x={day2_icon_x}"
                    );
                    assert!(
                        left >= FEELS_LIKE_MIN_LEFT_X,
                        "{language:?} {value}: feels-like ink starts at x={left}, \
                         left of the x={FEELS_LIKE_MIN_LEFT_X} budget"
                    );
                }
            }
        }
    }

    mod pick_today_or_tomorrow_max_tests {
        use super::*;

        #[test]
        fn today_greater_than_tomorrow_picks_today() {
            assert_eq!(
                pick_today_or_tomorrow_max(Some(10), Some(5)),
                Some((10, false))
            );
        }

        #[test]
        fn tomorrow_greater_than_today_picks_tomorrow() {
            assert_eq!(
                pick_today_or_tomorrow_max(Some(5), Some(10)),
                Some((10, true))
            );
        }

        #[test]
        fn tie_favors_tomorrow() {
            assert_eq!(
                pick_today_or_tomorrow_max(Some(7), Some(7)),
                Some((7, true))
            );
        }

        #[test]
        fn only_today_has_data() {
            assert_eq!(
                pick_today_or_tomorrow_max(Some(3), None::<u16>),
                Some((3, false))
            );
        }

        #[test]
        fn only_tomorrow_has_data() {
            assert_eq!(
                pick_today_or_tomorrow_max(None::<u16>, Some(3)),
                Some((3, true))
            );
        }

        #[test]
        fn neither_has_data() {
            assert_eq!(pick_today_or_tomorrow_max(None::<u16>, None::<u16>), None);
        }
    }

    /// Covers `relative_humidity: None` (Open-Meteo nulls it out past its
    /// model horizon): the current-hour/max value falls back to not-available,
    /// and the max stays correct when only one of today/tomorrow has data.
    mod missing_relative_humidity {
        use super::*;
        use crate::domain::models::{HourlyForecast, Precipitation, Wind};

        fn hourly_at(time: Timestamp, relative_humidity: Option<u16>) -> HourlyForecast {
            HourlyForecast {
                time,
                temperature: Temperature::celsius(20.0),
                apparent_temperature: Temperature::celsius(18.0),
                wind: Wind::new(10, 15),
                precipitation: Precipitation::new(Some(0), None, Some(0)),
                uv_index: 3,
                relative_humidity,
                is_night: false,
                cloud_cover: None,
                weather_code: None,
            }
        }

        fn utc_settings() -> DashboardSettings {
            let mut settings = DashboardSettings::load_test_config().unwrap();
            settings.misc.timezone = TimeZone::UTC;
            settings
        }

        #[test]
        fn current_hour_and_max_fall_back_to_not_available() {
            let settings = utc_settings();
            let clock = FixedClock::new("2025-01-01T12:00:00Z".parse::<Timestamp>().unwrap());
            let hourly_forecast_data = vec![
                hourly_at("2025-01-01T12:00:00Z".parse::<Timestamp>().unwrap(), None),
                hourly_at("2025-01-01T13:00:00Z".parse::<Timestamp>().unwrap(), None),
            ];

            let mut builder = ContextBuilder::new(&settings, &clock);
            builder.with_hourly_forecast_data(hourly_forecast_data, &clock);
            let context = &builder.context;

            assert_eq!(context.current_hour_relative_humidity, NOT_AVAILABLE);
            assert_eq!(
                context.current_hour_relative_humidity_icon,
                HumidityIconName::from(0).icon_path(&builder.icon_ctx)
            );
            assert_eq!(context.max_relative_humidity, NOT_AVAILABLE);
        }

        /// Today's window (12:00-00:00 UTC) is all `None`; tomorrow's window
        /// (00:00-12:00 UTC) has one `Some` value. The max must come from
        /// tomorrow, not collapse to not-available because today has no data.
        #[test]
        fn max_ignores_null_today_and_falls_through_to_tomorrow() {
            let settings = utc_settings();
            let clock = FixedClock::new("2025-01-01T12:00:00Z".parse::<Timestamp>().unwrap());
            let hourly_forecast_data = vec![
                hourly_at("2025-01-01T12:00:00Z".parse::<Timestamp>().unwrap(), None),
                hourly_at("2025-01-01T23:00:00Z".parse::<Timestamp>().unwrap(), None),
                hourly_at(
                    "2025-01-02T01:00:00Z".parse::<Timestamp>().unwrap(),
                    Some(80),
                ),
            ];

            let mut builder = ContextBuilder::new(&settings, &clock);
            builder.with_hourly_forecast_data(hourly_forecast_data, &clock);
            let context = &builder.context;

            assert_eq!(context.max_relative_humidity, "80");
            assert_eq!(
                context.max_relative_humidity_font_style,
                FontStyle::Italic.to_string()
            );
        }
    }

    /// The local day is 23 or 25 hours long, or starts at 01:00, on days when
    /// the clocks change.
    mod clock_change_days {
        use super::*;
        use crate::configs::settings::HourFormat;
        use crate::domain::models::{HourlyForecast, Precipitation, Wind};

        fn hourly_at(time: &str, relative_humidity: u16) -> HourlyForecast {
            HourlyForecast {
                time: time.parse().unwrap(),
                temperature: Temperature::celsius(20.0),
                apparent_temperature: Temperature::celsius(18.0),
                wind: Wind::new(10, 15),
                precipitation: Precipitation::new(Some(0), None, Some(0)),
                uv_index: 3,
                relative_humidity: Some(relative_humidity),
                is_night: false,
                cloud_cover: None,
                weather_code: None,
            }
        }

        /// Font style of the max humidity cell: italic means the peak is tomorrow.
        fn max_humidity_style(timezone: &str, now: &str, peak: &str) -> String {
            let mut settings = DashboardSettings::load_test_config().unwrap();
            settings.misc.timezone = TimeZone::get(timezone).unwrap();
            let clock = FixedClock::from_rfc3339(now).unwrap();
            let mut builder = ContextBuilder::new(&settings, &clock);
            builder
                .with_hourly_forecast_data(vec![hourly_at(now, 50), hourly_at(peak, 90)], &clock);
            assert_eq!(builder.context.max_relative_humidity, "90");
            builder.context.max_relative_humidity_font_style
        }

        #[test]
        fn midnight_after_a_23_hour_day_is_tomorrow() {
            // 09:00 on 4 October, and 00:00 on 5 October, in Melbourne.
            let style = max_humidity_style(
                "Australia/Melbourne",
                "2026-10-03T22:00:00Z",
                "2026-10-04T13:00:00Z",
            );
            assert_eq!(style, FontStyle::Italic.to_string());
        }

        #[test]
        fn last_hour_of_a_25_hour_day_is_today() {
            // 09:00 and 23:00 on 5 April in Melbourne.
            let style = max_humidity_style(
                "Australia/Melbourne",
                "2026-04-04T23:00:00Z",
                "2026-04-05T13:00:00Z",
            );
            assert_eq!(style, FontStyle::Normal.to_string());
        }

        /// Context for 30 hours of data from `now` in Melbourne, with the
        /// highest humidity at index `peak`.
        fn melbourne_context(now: &str, peak: i64) -> Context {
            let mut settings = DashboardSettings::load_test_config().unwrap();
            settings.misc.timezone = TimeZone::get("Australia/Melbourne").unwrap();
            settings.render_options.hour_format = HourFormat::TwentyFour;
            let clock = FixedClock::from_rfc3339(now).unwrap();
            let hours = (0..30)
                .map(|i| {
                    let time = clock.now_utc() + SignedDuration::from_hours(i);
                    hourly_at(&time.to_string(), if i == peak { 90 } else { 50 })
                })
                .collect();
            let mut builder = ContextBuilder::new(&settings, &clock);
            builder.with_hourly_forecast_data(hours, &clock);
            builder.context
        }

        #[test]
        fn hour_25_is_outside_the_forecast_window() {
            // Runs at 00:00 on 5 April; index 24 is 23:00 the same day.
            let context = melbourne_context("2026-04-04T13:00:00Z", 24);
            assert_eq!(context.max_relative_humidity, "50");
            assert_eq!(context.tomorrow_marker, "");
            assert!(context.x_labels.ends_with(">23:00</text>"));
        }

        #[test]
        fn chart_midnight_matches_the_max_column() {
            // 01:00 on the 23-hour day, 00:00 on the 23-hour day, and 01:00 on
            // the 25-hour day.
            for (now, midnight, marker_x, last_label) in [
                ("2026-10-03T15:00:00Z", 22, Some("550"), "02:00"),
                ("2026-10-03T14:00:00Z", 23, Some("575"), "01:00"),
                ("2026-04-04T14:00:00Z", 24, None, "00:00"),
            ] {
                let style = |peak| melbourne_context(now, peak).max_relative_humidity_font_style;
                assert_eq!(style(midnight - 1), FontStyle::Normal.to_string(), "{now}");
                if midnight < 24 {
                    assert_eq!(style(midnight), FontStyle::Italic.to_string(), "{now}");
                }

                let context = melbourne_context(now, 0);
                match marker_x {
                    Some(x) => assert!(
                        context.tomorrow_marker.contains(&format!(r#"x1="{x}""#)),
                        "{now}: {}",
                        context.tomorrow_marker
                    ),
                    None => assert_eq!(context.tomorrow_marker, "", "{now}"),
                }
                assert!(
                    context.x_labels.ends_with(&format!(">{last_label}</text>")),
                    "{now}: {}",
                    context.x_labels
                );
            }
        }

        #[test]
        fn day_without_a_midnight_renders() {
            // Cairo's clocks jump from 00:00 to 01:00 on 24 April.
            let style = max_humidity_style(
                "Africa/Cairo",
                "2026-04-24T08:00:00Z",
                "2026-04-24T20:00:00Z",
            );
            assert_eq!(style, FontStyle::Normal.to_string());
        }
    }

    /// Regression test for Issue #16: forecast date names were computed from
    /// UTC timestamps, so converting to local time could shift the date to
    /// the previous/next day and leave day 7 unpopulated ("NA").
    mod issue_16_seventh_day_regression {
        use super::*;

        /// 7 days of mock forecast data starting from `start_date` (local calendar days).
        fn mock_daily_forecast(start_date: civil::Date, num_days: usize) -> Vec<DailyForecast> {
            (0..num_days)
                .map(|i| {
                    let date = start_date + (i as i64).days();
                    let naive_datetime = date.at(6, 30, 0, 0);
                    DailyForecast {
                        date: Some(date),
                        temp_max: Some(Temperature::celsius(20.0 + i as f32)),
                        temp_min: Some(Temperature::celsius(10.0 + i as f32)),
                        precipitation: None,
                        astronomical: Some(Astronomical {
                            sunrise_time: Some(naive_datetime),
                            sunset_time: Some(naive_datetime),
                        }),
                        cloud_cover: None,
                        weather_code: None,
                    }
                })
                .collect()
        }

        /// Clock: Oct 26, 2025, 9:00 AM Melbourne (UTC+11) = Oct 25, 2025, 22:00 UTC.
        /// Forecast data: 7 days starting from Oct 26 (today) as civil::Date values.
        /// day_index 0 = today (Oct 26, sunrise/sunset only); day_index 1-6 fill
        /// day2-day7 with temp/icon data from Oct 27-Nov 1.
        #[test]
        fn all_seven_days_are_populated() {
            let clock = FixedClock::from_rfc3339("2025-10-25T22:00:00Z")
                .expect("failed to create fixed clock");
            let start_date = civil::date(2025, 10, 26);
            let daily_forecast_data = mock_daily_forecast(start_date, 7);

            let settings = DashboardSettings::load_test_config().unwrap();
            let mut builder = ContextBuilder::new(&settings, &clock);
            builder.with_daily_forecast_data(daily_forecast_data, &clock);
            let context = &builder.context;

            assert_eq!(context.day2_name, "Mon", "day 2 should be Monday (Oct 27)");
            assert_eq!(context.day2_mintemp, "11");
            assert_eq!(context.day2_maxtemp, "21");

            assert_eq!(context.day3_name, "Tue", "day 3 should be Tuesday (Oct 28)");
            assert_eq!(context.day3_mintemp, "12");
            assert_eq!(context.day3_maxtemp, "22");

            assert_eq!(
                context.day4_name, "Wed",
                "day 4 should be Wednesday (Oct 29)"
            );
            assert_eq!(context.day4_mintemp, "13");
            assert_eq!(context.day4_maxtemp, "23");

            assert_eq!(
                context.day5_name, "Thu",
                "day 5 should be Thursday (Oct 30)"
            );
            assert_eq!(context.day5_mintemp, "14");
            assert_eq!(context.day5_maxtemp, "24");

            assert_eq!(context.day6_name, "Fri", "day 6 should be Friday (Oct 31)");
            assert_eq!(context.day6_mintemp, "15");
            assert_eq!(context.day6_maxtemp, "25");

            assert_eq!(context.day7_name, "Sat", "day 7 should be Saturday (Nov 1)");
            assert_eq!(context.day7_mintemp, "16");
            assert_eq!(context.day7_maxtemp, "26");

            assert_ne!(
                context.day7_name, "NA",
                "day 7 name is 'NA' - timezone bug is present"
            );
        }
    }

    /// Tests for the multi-error priority system: when multiple errors/warnings
    /// occur, the highest priority error is displayed
    /// (ApiError > NetworkError > IncompleteData, per `DashboardError::priority`).
    mod error_priority_display {
        use super::*;
        use crate::dashboard::chart::ElementVisibility;

        /// `ContextBuilder::new` requires a clock, but only reads it when
        /// `dev.enable_debug_logs` is true (off by default in test config) —
        /// tests below that don't otherwise need a clock use this placeholder.
        fn placeholder_clock() -> FixedClock {
            FixedClock::new("2025-01-01T00:00:00Z".parse::<Timestamp>().unwrap())
        }

        #[test]
        fn single_validation_error_displays() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Only 5 days available".to_string(),
            });

            let context = builder.context;
            assert_eq!(context.diagnostic_message, "Incomplete Data");
            assert_eq!(
                context.diagnostic_visibility,
                ElementVisibility::Visible.to_string()
            );
            assert!(context.diagnostic_icons_svg.contains("code-yellow.svg"));
        }

        #[test]
        fn single_api_warning_displays() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_warning(DashboardError::NetworkError {
                details: "Using cached data".to_string(),
            });

            let context = builder.context;
            assert_eq!(context.diagnostic_message, "API unreachable -> Stale Data");
            assert_eq!(
                context.diagnostic_visibility,
                ElementVisibility::Visible.to_string()
            );
            assert!(context.diagnostic_icons_svg.contains("code-orange.svg"));
        }

        #[test]
        fn high_priority_api_error_overrides_low_priority_incomplete_data() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Only 5 days available".to_string(),
            });
            builder.with_warning(DashboardError::ApiError {
                details: "Server returned error 500".to_string(),
            });

            let context = builder.context;

            assert_eq!(context.diagnostic_message, "API error -> Stale Data");
            assert!(
                context.diagnostic_icons_svg.contains("code-red.svg"),
                "expected red icon for ApiError in cascading SVG"
            );
            assert_eq!(
                context.diagnostic_visibility,
                ElementVisibility::Visible.to_string()
            );
        }

        #[test]
        fn medium_priority_overrides_low_priority() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Only 5 days available".to_string(),
            });
            builder.with_warning(DashboardError::NetworkError {
                details: "Using cached data".to_string(),
            });

            let context = builder.context;

            assert_eq!(context.diagnostic_message, "API unreachable -> Stale Data");
            assert!(
                context.diagnostic_icons_svg.contains("code-orange.svg"),
                "expected orange icon for NetworkError in cascading SVG"
            );
        }

        #[test]
        fn order_doesnt_matter_highest_priority_wins() {
            let clock = placeholder_clock();
            let settings1 = DashboardSettings::load_test_config().unwrap();
            let mut builder1 = ContextBuilder::new(&settings1, &clock);
            let settings2 = DashboardSettings::load_test_config().unwrap();
            let mut builder2 = ContextBuilder::new(&settings2, &clock);

            builder1.with_validation_error(DashboardError::IncompleteData {
                details: "Issue 1".to_string(),
            });
            builder1.with_warning(DashboardError::ApiError {
                details: "Issue 2".to_string(),
            });

            builder2.with_warning(DashboardError::ApiError {
                details: "Issue 2".to_string(),
            });
            builder2.with_validation_error(DashboardError::IncompleteData {
                details: "Issue 1".to_string(),
            });

            assert_eq!(
                builder1.context.diagnostic_message,
                builder2.context.diagnostic_message
            );
            assert_eq!(
                builder1.context.diagnostic_icons_svg,
                builder2.context.diagnostic_icons_svg
            );
            assert!(builder1
                .context
                .diagnostic_icons_svg
                .contains("code-red.svg"));
        }

        #[test]
        fn multiple_errors_same_priority_shows_first() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Issue 1".to_string(),
            });
            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Issue 2".to_string(),
            });

            let context = builder.context;

            assert_eq!(context.diagnostic_message, "Incomplete Data");
            assert!(context.diagnostic_icons_svg.contains("code-yellow.svg"));
        }

        /// Real-world scenario: API is unreachable (medium priority), so cached
        /// data is used, and that cached data happens to be incomplete (low
        /// priority) — the higher-priority API warning should win.
        #[test]
        fn realistic_scenario_api_stale_and_incomplete_data() {
            let clock = FixedClock::new("2025-10-15T10:00:00Z".parse::<Timestamp>().unwrap());
            let settings = DashboardSettings::load_test_config().unwrap();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_warning(DashboardError::NetworkError {
                details: "Could not reach API server".to_string(),
            });

            let incomplete_daily_data: Vec<DailyForecast> = vec![]; // only 3 days instead of 7
            builder.with_daily_forecast_data(incomplete_daily_data, &clock);

            let context = builder.context;

            assert_eq!(context.diagnostic_message, "API unreachable -> Stale Data");
            assert!(context.diagnostic_icons_svg.contains("code-orange.svg"));
        }

        #[test]
        fn no_errors_hides_warning_display() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let builder = ContextBuilder::new(&settings, &clock);
            let context = builder.context;

            assert_eq!(
                context.diagnostic_visibility,
                ElementVisibility::Hidden.to_string()
            );
        }

        #[test]
        fn cascading_icons_svg_generated_for_multiple_errors() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_warning(DashboardError::NetworkError {
                details: "Network issue".to_string(),
            });
            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Missing days".to_string(),
            });
            builder.with_warning(DashboardError::ApiError {
                details: "Server error".to_string(),
            });

            let context = builder.context;

            assert_eq!(context.diagnostic_message, "API error -> Stale Data");
            assert!(context.diagnostic_icons_svg.contains("code-red.svg"));
            assert!(context.diagnostic_icons_svg.contains("code-orange.svg"));
            assert!(context.diagnostic_icons_svg.contains("code-yellow.svg"));

            let image_count = context.diagnostic_icons_svg.matches("<image").count();
            assert_eq!(image_count, 3, "should have 3 image tags for 3 diagnostics");
        }

        /// Icons should appear in reverse-priority order in the SVG markup
        /// (lowest priority first) so the lowest priority renders in back and
        /// the highest priority renders last, appearing in front.
        #[test]
        fn cascading_icons_are_sorted_by_priority() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Issue 1".to_string(),
            });
            builder.with_warning(DashboardError::NetworkError {
                details: "Issue 2".to_string(),
            });
            builder.with_warning(DashboardError::ApiError {
                details: "Issue 3".to_string(),
            });

            let context = builder.context;
            let svg = &context.diagnostic_icons_svg;
            let red_pos = svg.find("code-red.svg").unwrap();
            let orange_pos = svg.find("code-orange.svg").unwrap();
            let yellow_pos = svg.find("code-yellow.svg").unwrap();

            assert!(
                yellow_pos < orange_pos,
                "yellow should render before orange"
            );
            assert!(orange_pos < red_pos, "orange should render before red");
        }

        #[test]
        fn single_error_shows_one_icon() {
            let settings = DashboardSettings::load_test_config().unwrap();
            let clock = placeholder_clock();
            let mut builder = ContextBuilder::new(&settings, &clock);

            builder.with_validation_error(DashboardError::IncompleteData {
                details: "Only issue".to_string(),
            });

            let context = builder.context;
            let image_count = context.diagnostic_icons_svg.matches("<image").count();
            assert_eq!(image_count, 1, "should have 1 image tag for 1 diagnostic");
            assert!(context.diagnostic_icons_svg.contains("code-yellow.svg"));
        }
    }

    /// `with_daily_forecast_data` in a negative-UTC-offset timezone (New York,
    /// EST/UTC-5): verifies noon-UTC forecast timestamps map to the correct
    /// local date without shifting to the previous day.
    mod new_york_timezone_daily_forecast {
        use super::*;
        use crate::configs::settings::TemperatureUnit;
        use crate::domain::models::{Astronomical, Precipitation};

        fn temp_c(value: f32) -> Temperature {
            Temperature::new(value, TemperatureUnit::C)
        }

        fn ny_test_settings() -> DashboardSettings {
            let mut settings = DashboardSettings::load_test_config().unwrap();
            settings.misc.timezone = TimeZone::get("America/New_York").unwrap();
            settings
        }

        /// Current time: Dec 17, 2025 at 10:00 AM EST.
        #[test]
        fn with_daily_forecast_data_new_york_est() {
            let settings = ny_test_settings();
            let clock = FixedClock::new("2025-12-17T15:00:00Z".parse::<Timestamp>().unwrap());

            // Dec 17-23, 2025: Wed, Thu, Fri, Sat, Sun, Mon, Tue
            let daily_forecasts = vec![
                DailyForecast {
                    date: Some(civil::date(2025, 12, 17)),
                    temp_max: Some(temp_c(9.9)),
                    temp_min: Some(temp_c(-2.8)),
                    precipitation: Some(Precipitation::new(Some(10), None, Some(0))),
                    astronomical: Some(Astronomical {
                        // 12:19 UTC = 7:19 AM EST, 21:33 UTC = 4:33 PM EST
                        sunrise_time: Some("2025-12-17T07:19:00".parse().unwrap()),
                        sunset_time: Some("2025-12-17T16:33:00".parse().unwrap()),
                    }),
                    cloud_cover: None,
                    weather_code: None,
                },
                DailyForecast {
                    date: Some(civil::date(2025, 12, 18)),
                    temp_max: Some(temp_c(10.3)),
                    temp_min: Some(temp_c(-1.2)),
                    precipitation: Some(Precipitation::new(Some(30), None, Some(1))),
                    astronomical: None,
                    cloud_cover: None,
                    weather_code: None,
                },
                DailyForecast {
                    date: Some(civil::date(2025, 12, 19)),
                    temp_max: Some(temp_c(11.5)),
                    temp_min: Some(temp_c(1.9)),
                    precipitation: Some(Precipitation::new(Some(50), None, Some(2))),
                    astronomical: None,
                    cloud_cover: None,
                    weather_code: None,
                },
                DailyForecast {
                    date: Some(civil::date(2025, 12, 20)),
                    temp_max: Some(temp_c(2.2)),
                    temp_min: Some(temp_c(-1.1)),
                    precipitation: None,
                    astronomical: None,
                    cloud_cover: None,
                    weather_code: None,
                },
                DailyForecast {
                    date: Some(civil::date(2025, 12, 21)),
                    temp_max: Some(temp_c(7.2)),
                    temp_min: Some(temp_c(1.7)),
                    precipitation: None,
                    astronomical: None,
                    cloud_cover: None,
                    weather_code: None,
                },
                DailyForecast {
                    date: Some(civil::date(2025, 12, 22)),
                    temp_max: Some(temp_c(5.0)),
                    temp_min: Some(temp_c(-1.5)),
                    precipitation: None,
                    astronomical: None,
                    cloud_cover: None,
                    weather_code: None,
                },
                DailyForecast {
                    date: Some(civil::date(2025, 12, 23)),
                    temp_max: Some(temp_c(1.3)),
                    temp_min: Some(temp_c(-3.0)),
                    precipitation: None,
                    astronomical: None,
                    cloud_cover: None,
                    weather_code: None,
                },
            ];

            let mut builder = ContextBuilder::new(&settings, &clock);
            builder.with_daily_forecast_data(daily_forecasts, &clock);
            let context = builder.context;

            // Dec 18-23: Thu, Fri, Sat, Sun, Mon, Tue
            assert_eq!(context.day2_name, "Thu");
            assert_eq!(context.day3_name, "Fri");
            assert_eq!(context.day4_name, "Sat");
            assert_eq!(context.day5_name, "Sun");
            assert_eq!(context.day6_name, "Mon");
            assert_eq!(context.day7_name, "Tue");

            // Day 0 (today, Dec 17) - only sunrise/sunset used
            assert_eq!(context.sunrise_time, "07:19");
            assert_eq!(context.sunset_time, "16:33");

            assert_eq!(context.day2_maxtemp, "10"); // 10.3°C → 10
            assert_eq!(context.day2_mintemp, "-1"); // -1.2°C → -1
            assert_eq!(context.day3_maxtemp, "12"); // 11.5°C → 12
            assert_eq!(context.day3_mintemp, "2"); // 1.9°C → 2
            assert_eq!(context.day4_maxtemp, "2"); // 2.2°C → 2
            assert_eq!(context.day4_mintemp, "-1"); // -1.1°C → -1
            assert_eq!(context.day5_maxtemp, "7"); // 7.2°C → 7
            assert_eq!(context.day5_mintemp, "2"); // 1.7°C → 2
            assert_eq!(context.day6_maxtemp, "5"); // 5.0°C → 5
            assert_eq!(context.day6_mintemp, "-2"); // -1.5°C → -2
            assert_eq!(context.day7_maxtemp, "1"); // 1.3°C → 1
            assert_eq!(context.day7_mintemp, "-3"); // -3.0°C → -3
        }

        /// Critical case: 2025-12-17T12:00:00Z → 2025-12-17T07:00:00-05:00
        /// (same day) — noon UTC timestamps must not shift the date in EST.
        #[test]
        fn noon_utc_prevents_date_shift_in_est() {
            let settings = ny_test_settings();
            // Fixed clock: Dec 17, 2025 at 2:00 AM EST (early morning)
            let clock = FixedClock::new("2025-12-17T07:00:00Z".parse::<Timestamp>().unwrap());

            let daily_forecasts = vec![
                (17, 10.0, -3.0),
                (18, 11.0, -2.0),
                (19, 12.0, -1.0),
                (20, 13.0, 0.0),
                (21, 14.0, 1.0),
                (22, 15.0, 2.0),
                (23, 16.0, 3.0),
            ]
            .into_iter()
            .map(|(day, temp_max, temp_min)| DailyForecast {
                date: Some(civil::date(2025, 12, day)),
                temp_max: Some(temp_c(temp_max)),
                temp_min: Some(temp_c(temp_min)),
                precipitation: None,
                astronomical: None,
                cloud_cover: None,
                weather_code: None,
            })
            .collect();

            let mut builder = ContextBuilder::new(&settings, &clock);
            builder.with_daily_forecast_data(daily_forecasts, &clock);
            let context = builder.context;

            // All days should be correctly assigned despite early morning test time
            assert_eq!(context.day2_name, "Thu");
            assert_eq!(context.day2_maxtemp, "11"); // Dec 18 data goes to day2
            assert_eq!(context.day3_maxtemp, "12"); // Dec 19 data goes to day3
            assert_eq!(context.day4_maxtemp, "13"); // Dec 20 data goes to day4
            assert_eq!(context.day5_maxtemp, "14"); // Dec 21 data goes to day5
            assert_eq!(context.day6_maxtemp, "15"); // Dec 22 data goes to day6
            assert_eq!(context.day7_maxtemp, "16"); // Dec 23 data goes to day7
        }

        #[test]
        fn skips_past_dates() {
            let settings = ny_test_settings();
            // Fixed clock: Dec 19, 2025 at 10:00 AM EST
            let clock = FixedClock::new("2025-12-19T15:00:00Z".parse::<Timestamp>().unwrap());

            // Includes past dates (Dec 17, 18) which should be skipped
            let daily_forecasts = vec![
                (17, 10.0, -3.0),
                (18, 11.0, -2.0),
                (19, 12.0, -1.0),
                (20, 13.0, 0.0),
                (21, 14.0, 1.0),
                (22, 15.0, 2.0),
                (23, 16.0, 3.0),
                (24, 17.0, 4.0),
                (25, 18.0, 5.0),
            ]
            .into_iter()
            .map(|(day, temp_max, temp_min)| DailyForecast {
                date: Some(civil::date(2025, 12, day)),
                temp_max: Some(temp_c(temp_max)),
                temp_min: Some(temp_c(temp_min)),
                precipitation: None,
                astronomical: None,
                cloud_cover: None,
                weather_code: None,
            })
            .collect();

            let mut builder = ContextBuilder::new(&settings, &clock);
            builder.with_daily_forecast_data(daily_forecasts, &clock);
            let context = builder.context;

            // Dec 19 is today (day 0), so day2 should be Dec 20 (Sat)
            assert_eq!(context.day2_name, "Sat");
            assert_eq!(context.day2_maxtemp, "13"); // Dec 20 → day2
            assert_eq!(context.day3_maxtemp, "14"); // Dec 21 → day3
            assert_eq!(context.day4_maxtemp, "15"); // Dec 22 → day4
            assert_eq!(context.day5_maxtemp, "16"); // Dec 23 → day5
            assert_eq!(context.day6_maxtemp, "17"); // Dec 24 → day6
            assert_eq!(context.day7_maxtemp, "18"); // Dec 25 → day7
        }
    }
}
