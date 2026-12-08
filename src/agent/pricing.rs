#[derive(Clone, Copy, Debug)]
struct ModelRates {
    input_per_million_usd: f64,
    cached_per_million_usd: f64,
    output_per_million_usd: f64,
}

pub fn compute_cost_usd_micros(
    model: &str,
    input_tokens: i64,
    cached_tokens: i64,
    output_tokens: i64,
    reported_cost_usd: Option<f64>,
) -> i64 {
    if let Some(cost_usd) = reported_cost_usd
        && cost_usd.is_finite()
        && cost_usd >= 0.0
    {
        return (cost_usd * 1_000_000.0).round() as i64;
    }

    let rates = rates_for_model(model);
    let cached = cached_tokens.max(0);
    let uncached_input = (input_tokens.max(0) - cached).max(0);
    let output = output_tokens.max(0);

    let cost_usd = (uncached_input as f64 * rates.input_per_million_usd
        + cached as f64 * rates.cached_per_million_usd
        + output as f64 * rates.output_per_million_usd)
        / 1_000_000.0;

    (cost_usd * 1_000_000.0).round() as i64
}

fn rates_for_model(model: &str) -> ModelRates {
    let lower = model.to_ascii_lowercase();

    if lower.contains("claude-opus") {
        ModelRates {
            input_per_million_usd: 15.0,
            cached_per_million_usd: 1.5,
            output_per_million_usd: 75.0,
        }
    } else if lower.contains("claude-sonnet") {
        ModelRates {
            input_per_million_usd: 3.0,
            cached_per_million_usd: 0.3,
            output_per_million_usd: 15.0,
        }
    } else if lower.contains("claude-haiku") {
        ModelRates {
            input_per_million_usd: 0.8,
            cached_per_million_usd: 0.08,
            output_per_million_usd: 4.0,
        }
    } else if lower.contains("gemini") && lower.contains("flash") {
        ModelRates {
            input_per_million_usd: 0.15,
            cached_per_million_usd: 0.0375,
            output_per_million_usd: 0.6,
        }
    } else if lower.contains("gemini") {
        ModelRates {
            input_per_million_usd: 1.25,
            cached_per_million_usd: 0.31,
            output_per_million_usd: 10.0,
        }
    } else if lower.contains("gpt-5") || lower.contains("gpt-6") {
        ModelRates {
            input_per_million_usd: 2.5,
            cached_per_million_usd: 0.625,
            output_per_million_usd: 10.0,
        }
    } else if lower.contains("mini") || lower.contains("nano") {
        ModelRates {
            input_per_million_usd: 0.25,
            cached_per_million_usd: 0.06,
            output_per_million_usd: 1.0,
        }
    } else {
        ModelRates {
            input_per_million_usd: 1.0,
            cached_per_million_usd: 0.25,
            output_per_million_usd: 4.0,
        }
    }
}
