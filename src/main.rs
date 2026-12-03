use dioxus::prelude::*;
mod audio;
mod views;

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        document::Meta { name: "viewport", content: "width=device-width, initial-scale=1, viewport-fit=cover" }
        document::Link { rel: "icon", href: asset!("/assets/icon.png") }
        document::Stylesheet { href: asset!("/assets/styling/main.css") }
        views::Home {}
    }
}
