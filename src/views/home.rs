use crate::audio::{self, AudioEngine};
use dioxus::prelude::*;
use std::{cell::RefCell, rc::Rc};

const FREQUENCIES: [&str; 5] = ["60", "230", "910", "3.6k", "14k"];
const PRESETS: [(&str, [i32; 5]); 5] = [
    ("Flat", [0, 0, 0, 0, 0]),
    ("Bass boost", [8, 5, 0, -2, 1]),
    ("Vocal", [-3, 0, 6, 4, 1]),
    ("Warm", [5, 3, 1, -1, -3]),
    ("Bright", [-2, -1, 1, 4, 7]),
];

#[component]
pub fn Home() -> Element {
    let mut bands = use_signal(|| [0_i32; 5]);
    let mut preset = use_signal(|| "Flat".to_string());
    let mut enabled = use_signal(|| true);
    let mut bass = use_signal(|| 0_i32);
    let mut treble = use_signal(|| 0_i32);
    let mut error = use_signal(|| None::<String>);
    let mut retry = use_signal(|| 0_u32);
    let engine = use_hook(|| Rc::new(RefCell::new(AudioEngine::default())));
    use_effect(move || {
        let _ = retry();
        let levels = audio::gains(bands(), bass(), treble());
        match engine.borrow_mut().apply(enabled(), levels) {
            Ok(_) => error.set(None),
            Err(detail) => {
                error.set(Some(detail));
            }
        }
    });
    let selected_preset = if bass() != 0 || treble() != 0 {
        "Custom".to_string()
    } else {
        preset()
    };
    let values = bands();
    let levels = audio::gains(values, bass(), treble());
    let points = levels
        .iter()
        .enumerate()
        .map(|(i, gain)| format!("{},{}", 20 + i * 100, 80.0 - gain * 6.0))
        .collect::<Vec<_>>()
        .join(" ");
    rsx! {
        main { class: "app",
            header { class: "app-header",
                div { class: "brand", span { class: "brand-mark", "Ⅲ" } "mixer" span { class: "brand-dot", "." } }
            }
            if let Some(detail) = error() {
                div { class: "engine-error", role: "status",
                    details { summary { "Audio unavailable" } p { "{detail}" } p { "This phone may block output-mix effects. Try closing other equalizers, then retry." } }
                    button { class: "text-button", onclick: move |_| retry += 1, "Retry" }
                }
            }
            section { class: "panel eq-panel",
                div { class: "section-heading",
                    h2 { "Equalizer" }
                    div { class: "section-heading", gap: "16px",
                    button { class: "text-button", onclick: move |_| { bands.set([0; 5]); bass.set(0); treble.set(0); preset.set("Flat".into()); }, "↺ Reset" }
                button { class: if enabled() && error().is_none() { "power active" } else { "power" },
                    r#type: "button", "aria-label": "Enable audio effects", "aria-pressed": enabled(),
                    onclick: move |_| enabled.toggle(),
                    svg {
                        width: "22", height: "22", view_box: "0 0 24 24",
                        fill: "none", stroke: "currentColor", stroke_width: "2",
                        stroke_linecap: "round", "aria-hidden": "true",
                        style: "vertical-align: middle",
                        path { d: "M12 3v9M6.34 6.34a8 8 0 1 0 11.32 0" }
                    }
                }
                    }
                }
                div { class: "preset-list", "aria-label": "Equalizer presets",
                    for (name, settings) in PRESETS {
                        button { class: if selected_preset == name { "preset selected" } else { "preset" },
                            "aria-pressed": selected_preset == name,
                            onclick: move |_| { bands.set(settings); bass.set(0); treble.set(0); preset.set(name.into()); }, "{name}"
                        }
                    }
                    if selected_preset == "Custom" { span { class: "custom-label", "Custom" } }
                }
                div { class: if enabled() { "eq-body" } else { "eq-body bypassed" },
                    div { class: "curve", "aria-hidden": "true",
                        span { class: "db-label top", "+12 dB" } span { class: "db-label middle", "0" } span { class: "db-label bottom", "−12 dB" }
                        svg { view_box: "0 0 440 160", preserve_aspect_ratio: "none",
                            line { x1: "0", y1: "8", x2: "440", y2: "8", class: "grid-line" }
                            line { x1: "0", y1: "80", x2: "440", y2: "80", class: "grid-line zero-line" }
                            line { x1: "0", y1: "152", x2: "440", y2: "152", class: "grid-line" }
                            for i in 0..5 {
                                circle { class: "curve-dot", cx: "0", cy: "0", r: "4", style: "transform: translate({20 + i * 100}px, {80.0 - levels[i] * 6.0}px)" }
                            }
                            polyline { points: "{points}", fill: "none", stroke: "#c5f56a", stroke_width: "3", stroke_linejoin: "round", vector_effect: "non-scaling-stroke" }
                        }
                    }
                    div { class: "faders",
                        for i in 0..5 {
                            div { class: "fader",
                                output { "for": "band-{i}", class: "band-value", "{values[i]:+}" }
                                input { id: "band-{i}", class: "vertical-slider", r#type: "range", min: "-12", max: "12", step: "1", value: "{values[i]}", disabled: !enabled(),
                                    "aria-label": "{FREQUENCIES[i]} Hz gain", "aria-valuetext": "{values[i]} decibels",
                                    oninput: move |event| { if let Ok(value) = event.value().parse::<i32>() { bands.write()[i] = value; preset.set("Custom".into()); } }
                                }
                                label { r#for: "band-{i}", "{FREQUENCIES[i]}" } span { class: "unit", "Hz" }
                            }
                        }
                    }
                }
                div { class: "panel-footer", span { class: "small-dot" } "5 bands" span { "±12 dB" } }
            }
            section { class: "tone-grid",
                ToneControl { title: "Bass", symbol: "≋", value: bass, enabled: enabled() }
                ToneControl { title: "Treble", symbol: "✳", value: treble, enabled: enabled() }
            }

        }
    }
}

#[component]
fn ToneControl(title: String, symbol: String, mut value: Signal<i32>, enabled: bool) -> Element {
    let id = format!("tone-{}", title.to_lowercase());
    let angle = value() as f32 * 10.0;
    rsx! {
        article { class: if enabled { "panel tone-card" } else { "panel tone-card bypassed" },
            div { class: "tone-heading",
                span { class: "tone-symbol", "aria-hidden": "true", "{symbol}" }
                span { class: "tone-dial", "aria-hidden": "true", style: "transform: rotate({angle}deg)", span {} }
            }
            output { class: "tone-value", "for": "{id}", "{value():+} " span { "dB" } }
            label { class: "tone-title", r#for: "{id}", "{title}" }
            input { id: "{id}", r#type: "range", min: "-12", max: "12", step: "1", value: "{value}", disabled: !enabled,
                "aria-label": "{title}", "aria-valuetext": "{value} decibels",
                oninput: move |event| { if let Ok(next) = event.value().parse() { value.set(next); } }
            }
            div { class: "range-labels", span { "−12" } span { "0" } span { "+12" } }
        }
    }
}
