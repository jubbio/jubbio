//! Open-Meteo wire DTOs (open-meteo.com/en/docs and /en/docs/geocoding-api),
//! converted to the same local-time forecast slices as WeatherWidget.tsx.
use super::weather_scene::ItemCondition as Condition;
use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub region: Option<String>,
    pub lat: f64,
    pub lon: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Forecast {
    pub temp: Option<f64>,
    pub feels: Option<f64>,
    pub humidity: Option<f64>,
    pub wind: Option<f64>,
    pub rain: f64,
    pub uv: f64,
    pub sunrise: Option<String>,
    pub sunset: Option<String>,
    pub condition: Condition,
    pub day: bool,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub hours: Vec<Hour>,
    pub days: Vec<Day>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hour {
    pub time: String,
    pub temp: Option<f64>,
    pub condition: Condition,
    pub day: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Day {
    pub date: String,
    pub high: Option<f64>,
    pub low: Option<f64>,
    pub condition: Condition,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForecastResponse {
    pub current: CurrentWeather,
    pub hourly: HourlyWeather,
    pub daily: DailyWeather,
}
#[derive(Debug, Clone, Deserialize)]
pub struct CurrentWeather {
    pub time: String,
    pub temperature_2m: Option<f64>,
    pub apparent_temperature: Option<f64>,
    pub relative_humidity_2m: Option<f64>,
    pub wind_speed_10m: Option<f64>,
    pub weather_code: Option<i64>,
    pub is_day: Option<i64>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct HourlyWeather {
    pub time: Vec<String>,
    pub temperature_2m: Vec<Option<f64>>,
    pub weather_code: Vec<Option<i64>>,
    pub is_day: Vec<Option<i64>>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct DailyWeather {
    pub time: Vec<String>,
    pub temperature_2m_max: Vec<Option<f64>>,
    pub temperature_2m_min: Vec<Option<f64>>,
    pub weather_code: Vec<Option<i64>>,
    pub sunrise: Vec<Option<String>>,
    pub sunset: Vec<Option<String>>,
    pub uv_index_max: Vec<Option<f64>>,
    pub precipitation_probability_max: Vec<Option<f64>>,
}
fn condition(code: Option<i64>) -> Condition {
    match code {
        Some(0..=1) => Condition::Clear,
        Some(2) => Condition::Partly,
        Some(3) => Condition::Cloudy,
        Some(45 | 48) => Condition::Fog,
        Some(51 | 53 | 55) => Condition::Drizzle,
        Some(56 | 57 | 66 | 67) => Condition::Freezing,
        Some(61 | 63 | 65 | 80..=82) => Condition::Rain,
        Some(71 | 73 | 75 | 77 | 85 | 86) => Condition::Snow,
        Some(95 | 96 | 99) => Condition::Storm,
        _ => Condition::Other,
    }
}
fn clock(value: &str) -> Option<String> {
    value.get(11..16).map(str::to_owned)
}
impl ForecastResponse {
    pub fn into_forecast(self) -> Result<Forecast, ApiError> {
        let h = self.hourly;
        let d = self.daily;
        if h.temperature_2m.len() != h.time.len()
            || h.weather_code.len() != h.time.len()
            || h.is_day.len() != h.time.len()
            || d.time.is_empty()
            || [
                &d.temperature_2m_max,
                &d.temperature_2m_min,
                &d.uv_index_max,
                &d.precipitation_probability_max,
            ]
            .iter()
            .any(|v| v.len() != d.time.len())
            || d.weather_code.len() != d.time.len()
            || d.sunrise.len() != d.time.len()
            || d.sunset.len() != d.time.len()
        {
            return Err(ApiError::local("inconsistent weather series lengths"));
        }
        let hours = h
            .time
            .iter()
            .position(|time| time > &self.current.time)
            .map(|first| {
                (first..h.time.len().min(first + 6))
                    .map(|i| {
                        Ok(Hour {
                            time: clock(&h.time[i]).ok_or_else(|| ApiError::local("invalid hourly weather time"))?,
                            temp: h.temperature_2m[i],
                            condition: condition(h.weather_code[i]),
                            day: h.is_day[i] == Some(1),
                        })
                    })
                    .collect::<Result<Vec<_>, ApiError>>()
            })
            .transpose()?
            .unwrap_or_default();
        let days = (1..d.time.len().min(5))
            .map(|i| Day {
                date: d.time[i].clone(),
                high: d.temperature_2m_max[i],
                low: d.temperature_2m_min[i],
                condition: condition(d.weather_code[i]),
            })
            .collect();
        Ok(Forecast {
            temp: self.current.temperature_2m,
            feels: self.current.apparent_temperature,
            humidity: self.current.relative_humidity_2m,
            wind: self.current.wind_speed_10m,
            rain: d.precipitation_probability_max[0].unwrap_or(0.0),
            uv: d.uv_index_max[0].unwrap_or(0.0),
            sunrise: d.sunrise[0].as_deref().and_then(clock),
            sunset: d.sunset[0].as_deref().and_then(clock),
            condition: condition(self.current.weather_code),
            day: self.current.is_day == Some(1),
            high: d.temperature_2m_max[0],
            low: d.temperature_2m_min[0],
            hours,
            days,
        })
    }
}
pub fn fetch_forecast(api: &AppApi, place: &Place) -> Result<Forecast, ApiError> {
    if !place.lat.is_finite() || !place.lon.is_finite() || place.lat.abs() > 90.0 || place.lon.abs() > 180.0 {
        return Err(ApiError::local("invalid weather coordinates"));
    }
    api.execute_args_body(
        "src/components/app/home/dashboard/WeatherWidget.tsx.fetchForecast#1",
        &json!({"place":place}),
        Target::External,
        None,
    )?
    .json::<ForecastResponse>()?
    .into_forecast()
}
pub fn search_places(api: &AppApi, name: &str, language: &str) -> Result<GeocodingResponse, ApiError> {
    api.execute_args_body(
        "src/components/app/home/dashboard/WeatherWidget.tsx.WeatherWidget#1",
        &json!({"name":name.trim(),"language":language}),
        Target::External,
        None,
    )?
    .json()
}
pub fn find_place(api: &AppApi, name: &str, language: &str) -> Result<GeocodingResponse, ApiError> {
    api.execute_args_body(
        "src/components/app/home/dashboard/WeatherWidget.tsx.WeatherWidget.search#1",
        &json!({"query":name,"suggestions":[],"active":-1,"language":language}),
        Target::External,
        None,
    )?
    .json()
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GeocodingResponse {
    #[serde(default)]
    pub results: Vec<GeocodingPlace>,
    pub generationtime_ms: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeocodingPlace {
    pub id: i64,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub elevation: Option<f64>,
    pub feature_code: Option<String>,
    pub country: Option<String>,
    pub country_code: Option<String>,
    pub country_id: Option<i64>,
    pub admin1: Option<String>,
    pub admin2: Option<String>,
    pub admin3: Option<String>,
    pub admin4: Option<String>,
    pub admin1_id: Option<i64>,
    pub admin2_id: Option<i64>,
    pub admin3_id: Option<i64>,
    pub admin4_id: Option<i64>,
    pub timezone: Option<String>,
    pub population: Option<i64>,
    pub postcodes: Option<Vec<String>>,
}
