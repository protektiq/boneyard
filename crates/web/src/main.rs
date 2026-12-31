//! The Boneyard web app, rendered in the browser.

use leptos::prelude::*;

fn main() {
    leptos::mount::mount_to_body(App);
}

#[component]
fn App() -> impl IntoView {
    view! {
        <main>
            <h1>"Boneyard"</h1>
            <p>{version_label()}</p>
        </main>
    }
}

fn version_label() -> String {
    format!("Engine version {}", engine::version())
}

#[cfg(test)]
mod tests {
    #[test]
    fn page_label_includes_the_engine_version() {
        assert!(super::version_label().contains(engine::version()));
    }
}
