//! From one unit into another, as typed in Start: `10 km in mi`, `72 f to c`, `1.5 gb in mb`.

/// What a unit measures. Only units of the same kind go into each other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Length,
    Mass,
    Volume,
    Speed,
    Area,
    Data,
    Time,
    Temperature,
}

/// Names as typed, the name to show, the kind, and how many of the kind's base unit one is.
const UNITS: &[(&[&str], &str, Kind, f64)] = &[
    (&["mm", "millimetre", "millimetres", "millimeter", "millimeters"], "mm", Kind::Length, 0.001),
    (&["cm", "centimetre", "centimetres", "centimeter", "centimeters"], "cm", Kind::Length, 0.01),
    (&["m", "metre", "metres", "meter", "meters"], "m", Kind::Length, 1.0),
    (&["km", "kilometre", "kilometres", "kilometer", "kilometers"], "km", Kind::Length, 1000.0),
    (&["in", "inch", "inches", "\""], "in", Kind::Length, 0.0254),
    (&["ft", "foot", "feet", "'"], "ft", Kind::Length, 0.3048),
    (&["yd", "yard", "yards"], "yd", Kind::Length, 0.9144),
    (&["mi", "mile", "miles"], "mi", Kind::Length, 1609.344),
    (&["nmi", "nautical"], "nmi", Kind::Length, 1852.0),
    (&["mg", "milligram", "milligrams"], "mg", Kind::Mass, 1e-6),
    (&["g", "gram", "grams"], "g", Kind::Mass, 0.001),
    (&["kg", "kilo", "kilos", "kilogram", "kilograms"], "kg", Kind::Mass, 1.0),
    (&["t", "tonne", "tonnes"], "t", Kind::Mass, 1000.0),
    (&["oz", "ounce", "ounces"], "oz", Kind::Mass, 0.028349523125),
    (&["lb", "lbs", "pound", "pounds"], "lb", Kind::Mass, 0.45359237),
    (&["st", "stone", "stones"], "st", Kind::Mass, 6.35029318),
    (&["ml", "millilitre", "millilitres", "milliliter", "milliliters"], "ml", Kind::Volume, 0.001),
    (&["l", "litre", "litres", "liter", "liters"], "l", Kind::Volume, 1.0),
    (&["tsp", "teaspoon", "teaspoons"], "tsp", Kind::Volume, 0.00492892159375),
    (&["tbsp", "tablespoon", "tablespoons"], "tbsp", Kind::Volume, 0.01478676478125),
    (&["floz"], "fl oz", Kind::Volume, 0.0295735295625),
    (&["cup", "cups"], "cups", Kind::Volume, 0.2365882365),
    (&["pt", "pint", "pints"], "pt", Kind::Volume, 0.473176473),
    (&["gal", "gallon", "gallons"], "gal", Kind::Volume, 3.785411784),
    (&["m/s", "mps"], "m/s", Kind::Speed, 1.0),
    (&["km/h", "kmh", "kph"], "km/h", Kind::Speed, 1.0 / 3.6),
    (&["mph"], "mph", Kind::Speed, 0.44704),
    (&["kn", "knot", "knots"], "kn", Kind::Speed, 1852.0 / 3600.0),
    (&["m2", "m²", "sqm"], "m²", Kind::Area, 1.0),
    (&["km2", "km²"], "km²", Kind::Area, 1e6),
    (&["ha", "hectare", "hectares"], "ha", Kind::Area, 1e4),
    (&["ft2", "ft²", "sqft"], "ft²", Kind::Area, 0.09290304),
    (&["acre", "acres"], "acres", Kind::Area, 4046.8564224),
    (&["b", "byte", "bytes"], "B", Kind::Data, 1.0),
    (&["kb", "kilobyte", "kilobytes"], "KB", Kind::Data, 1024.0),
    (&["mb", "megabyte", "megabytes"], "MB", Kind::Data, 1048576.0),
    (&["gb", "gigabyte", "gigabytes"], "GB", Kind::Data, 1073741824.0),
    (&["tb", "terabyte", "terabytes"], "TB", Kind::Data, 1099511627776.0),
    (&["s", "sec", "second", "seconds"], "s", Kind::Time, 1.0),
    (&["min", "minute", "minutes"], "min", Kind::Time, 60.0),
    (&["h", "hr", "hour", "hours"], "h", Kind::Time, 3600.0),
    (&["d", "day", "days"], "d", Kind::Time, 86400.0),
    (&["wk", "week", "weeks"], "wk", Kind::Time, 604800.0),
    (&["c", "°c", "celsius"], "°C", Kind::Temperature, 1.0),
    (&["f", "°f", "fahrenheit"], "°F", Kind::Temperature, 1.0),
    (&["k", "kelvin"], "K", Kind::Temperature, 1.0),
];

fn unit(name: &str) -> Option<&'static (&'static [&'static str], &'static str, Kind, f64)> {
    let low = name.to_lowercase();
    UNITS.iter().find(|u| u.0.contains(&low.as_str()))
}

/// Degrees as kelvin and back; the only units that do not begin at the same nothing.
fn kelvin(v: f64, unit: &str) -> f64 {
    match unit {
        "°C" => v + 273.15,
        "°F" => (v - 32.0) * 5.0 / 9.0 + 273.15,
        _ => v,
    }
}
fn degrees(k: f64, unit: &str) -> f64 {
    match unit {
        "°C" => k - 273.15,
        "°F" => (k - 273.15) * 9.0 / 5.0 + 32.0,
        _ => k,
    }
}

/// The answer and its unit, or nothing when this is not a question about units. `comma` as in `calc`.
pub fn convert(text: &str, comma: bool) -> Option<(f64, &'static str)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    // "10 km in mi", "10km in mi", and "to" or "as" for "in".
    let at = words.iter().rposition(|w| matches!(w.to_lowercase().as_str(), "in" | "to" | "as" | "="))?;
    let [to] = words.get(at + 1..)? else { return None };
    let first = words[..at].concat();
    let split = first.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-' | '+' | ' ')))?;
    let (number, from) = first.split_at(split);
    let number = if comma { number.replace('.', "").replace(',', ".") } else { number.replace(',', "") };
    let v: f64 = number.trim().parse().ok()?;
    let (from, to) = (unit(from)?, unit(to)?);
    if from.2 != to.2 || !v.is_finite() {
        return None;
    }
    let out = if from.2 == Kind::Temperature { degrees(kelvin(v, from.1), to.1) } else { v * from.3 / to.3 };
    out.is_finite().then_some((out, to.1))
}

/// A number as people write it: no more digits than mean something, and no trailing zeros.
pub fn show(v: f64) -> String {
    let digits = if v.abs() >= 100.0 {
        1
    } else if v.abs() >= 1.0 {
        2
    } else {
        4
    };
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { &s };
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn says(text: &str) -> Option<String> {
        convert(text, false).map(|(v, u)| format!("{} {u}", show(v)))
    }
    #[test]
    fn units_go_into_each_other() {
        assert_eq!(says("10 km in mi").as_deref(), Some("6.21 mi"));
        assert_eq!(says("10km to miles").as_deref(), Some("6.21 mi"));
        assert_eq!(says("72 f in c").as_deref(), Some("22.22 °C"));
        assert_eq!(says("-40 c to f").as_deref(), Some("-40 °F"));
        assert_eq!(says("0 c in k").as_deref(), Some("273.1 K"));
        assert_eq!(says("5 kg in lb").as_deref(), Some("11.02 lb"));
        assert_eq!(says("1.5 gb in mb").as_deref(), Some("1536 MB"));
        assert_eq!(says("90 min in h").as_deref(), Some("1.5 h"));
        assert_eq!(says("100 km/h in mph").as_deref(), Some("62.14 mph"));
        assert_eq!(says("2 Cups as ml").as_deref(), Some("473.2 ml"));
        assert_eq!(says("6 ft in cm").as_deref(), Some("182.9 cm"));
        assert_eq!(says("1 mm in km").as_deref(), Some("0 km"));
    }
    #[test]
    fn what_is_no_question_about_units_has_no_answer() {
        for no in ["", "10 km", "km in mi", "10 km in kg", "10 apples in mi", "log in to", "10 km in", "in mi", "sign in", "10 in"] {
            assert_eq!(says(no), None, "{no}");
        }
    }
    #[test]
    fn a_comma_can_be_the_decimal_point() {
        assert_eq!(convert("1,5 km in m", true).map(|x| show(x.0)).as_deref(), Some("1500"));
        assert_eq!(convert("1,500 m in km", false).map(|x| show(x.0)).as_deref(), Some("1.5"));
    }
}
