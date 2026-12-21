//! Free Open-Meteo geocoding + forecast client (no API key).

use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde_json::Value;
use thiserror::Error;

use crate::config::Endpoints;
use crate::lang::ReplyLang;

#[derive(Debug, Clone, PartialEq)]
pub struct WeatherReport {
    pub place: String,
    pub temperature: f64,
    pub feels_like: f64,
    pub wind_kmh: f64,
    pub humidity: f64,
    pub high: f64,
    pub low: f64,
    pub code: u32,
}

#[derive(Debug, Error, Clone)]
pub enum WeatherError {
    #[error("city not found")]
    NotFound,
    #[error("weather service error: {0}")]
    Network(String),
    #[error("unexpected weather response: {0}")]
    Parse(String),
}

#[async_trait]
pub trait Weather: Send + Sync {
    async fn forecast(&self, city: &str, lang: &str) -> Result<WeatherReport, WeatherError>;
}

pub struct OpenMeteo {
    http: Client,
    endpoints: Endpoints,
}

impl OpenMeteo {
    pub fn new(http: Client, endpoints: Endpoints) -> Self {
        Self { http, endpoints }
    }
}

fn short(err: &reqwest::Error) -> String {
    if err.is_timeout() {
        "timed out".to_string()
    } else if err.is_connect() {
        "could not connect".to_string()
    } else {
        err.to_string()
    }
}

#[async_trait]
impl Weather for OpenMeteo {
    async fn forecast(&self, city: &str, lang: &str) -> Result<WeatherReport, WeatherError> {
        let city = city.trim();
        if city.is_empty() {
            return Err(WeatherError::NotFound);
        }
        let geo_url = format!(
            "{}/search?name={}&count=1&language={}&format=json",
            self.endpoints.geocoding_base_url,
            urlencoding::encode(city),
            urlencoding::encode(if lang == "ru" { "ru" } else { "en" })
        );
        let geo_response = self
            .http
            .get(geo_url)
            .timeout(Duration::from_secs(9))
            .send()
            .await
            .map_err(|e| WeatherError::Network(short(&e)))?;
        if !geo_response.status().is_success() {
            return Err(WeatherError::Network(format!(
                "geocoding answered HTTP {}",
                geo_response.status().as_u16()
            )));
        }
        let geo: Value = geo_response
            .json()
            .await
            .map_err(|e| WeatherError::Parse(format!("geocoding: {e}")))?;
        let place = geo
            .get("results")
            .and_then(Value::as_array)
            .and_then(|rows| rows.first())
            .ok_or(WeatherError::NotFound)?;
        let name = place
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(city)
            .to_string();
        let latitude = place
            .get("latitude")
            .and_then(Value::as_f64)
            .ok_or_else(|| WeatherError::Parse("missing latitude".into()))?;
        let longitude = place
            .get("longitude")
            .and_then(Value::as_f64)
            .ok_or_else(|| WeatherError::Parse("missing longitude".into()))?;
        let country = place
            .get("country")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .map(str::to_string);

        let forecast_url = format!(
            "{}/forecast?latitude={latitude}&longitude={longitude}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code&daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto",
            self.endpoints.forecast_base_url
        );
        let response = self
            .http
            .get(forecast_url)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| WeatherError::Network(short(&e)))?;
        if !response.status().is_success() {
            return Err(WeatherError::Network(format!(
                "forecast answered HTTP {}",
                response.status().as_u16()
            )));
        }
        let body: Value = response
            .json()
            .await
            .map_err(|e| WeatherError::Parse(format!("forecast: {e}")))?;
        let display_name = match country {
            Some(country) if !country.is_empty() => format!("{name}, {country}"),
            _ => name,
        };
        parse_forecast(&body, &display_name)
    }
}

pub fn parse_forecast(body: &Value, place: &str) -> Result<WeatherReport, WeatherError> {
    let current = body
        .get("current")
        .ok_or_else(|| WeatherError::Parse("missing current block".into()))?;
    let num = |name: &str| -> Result<f64, WeatherError> {
        current
            .get(name)
            .and_then(Value::as_f64)
            .ok_or_else(|| WeatherError::Parse(format!("missing current.{name}")))
    };
    let daily = body.get("daily");
    let daily_value =
        |name: &str| -> Option<f64> { daily?.get(name)?.as_array()?.first()?.as_f64() };
    let temperature = num("temperature_2m")?;
    Ok(WeatherReport {
        place: place.to_string(),
        temperature,
        feels_like: num("apparent_temperature")?,
        wind_kmh: num("wind_speed_10m")?,
        humidity: num("relative_humidity_2m")?,
        high: daily_value("temperature_2m_max").unwrap_or(temperature),
        low: daily_value("temperature_2m_min").unwrap_or(temperature),
        code: current
            .get("weather_code")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
    })
}

fn weather_word(code: u32, lang: ReplyLang) -> &'static str {
    match lang {
        ReplyLang::Ru => match code {
            0 => "ясно",
            1 | 2 => "малооблачно",
            3 => "облачно",
            45 | 48 => "туман",
            51..=57 => "морось",
            61..=67 => "дождь",
            71..=77 => "снег",
            80..=82 => "ливни",
            85 | 86 => "снегопады",
            95..=99 => "гроза",
            _ => "переменная облачность",
        },
        ReplyLang::En => match code {
            0 => "clear",
            1 | 2 => "mostly clear",
            3 => "overcast",
            45 | 48 => "fog",
            51..=57 => "drizzle",
            61..=67 => "rain",
            71..=77 => "snow",
            80..=82 => "showers",
            85 | 86 => "snow showers",
            95..=99 => "thunderstorm",
            _ => "changeable skies",
        },
    }
}

fn whole(value: f64) -> String {
    if value.abs() < 0.5 {
        "0".to_string()
    } else {
        format!("{:.0}", value.round())
    }
}

/// Fresh phrasing for a forecast (no text copied from the original).
pub fn describe(report: &WeatherReport, lang: ReplyLang) -> String {
    let temp = whole(report.temperature);
    let feels = whole(report.feels_like);
    let wind = whole(report.wind_kmh);
    let humidity = whole(report.humidity);
    let high = whole(report.high);
    let low = whole(report.low);
    let sky = weather_word(report.code, lang);
    match lang {
        ReplyLang::Ru => format!(
            "Сейчас: {} — {temp} °C, {sky}; ощущается как {feels} °C. Ветер {wind} км/ч, влажность {humidity}%. Днём от {low} до {high} °C.",
            report.place
        ),
        ReplyLang::En => format!(
            "Right now in {}: {temp} °C, {sky}, feeling like {feels} °C. Wind {wind} km/h, humidity {humidity}%. Today's range is {low} to {high} °C.",
            report.place
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_current_and_daily_values() {
        let body = json!({
            "current": {
                "temperature_2m": -7.2,
                "apparent_temperature": -11.4,
                "relative_humidity_2m": 83.0,
                "wind_speed_10m": 4.1,
                "weather_code": 3
            },
            "daily": {"temperature_2m_max": [-5.0], "temperature_2m_min": [-9.2]}
        });
        let report = parse_forecast(&body, "Москва").unwrap();
        assert_eq!(report.temperature, -7.2);
        assert_eq!(report.high, -5.0);
        let ru = describe(&report, ReplyLang::Ru);
        assert!(ru.contains("Москва"));
        assert!(ru.contains("-7 °C"));
        assert!(ru.contains("облачно"));
        let en = describe(&report, ReplyLang::En);
        assert!(en.contains("-7 °C"));
        assert!(en.contains("overcast"));
    }

    #[test]
    fn missing_current_block_is_an_error() {
        assert!(parse_forecast(&json!({}), "Nowhere").is_err());
    }
}
