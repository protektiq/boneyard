//! What is told once a board of a world is solved. The words are the world
//! file's.

use engine::World;
use leptos::prelude::*;

#[derive(Clone)]
pub struct Story {
    line: String,
    /// Empty except on the boss.
    ending: Vec<String>,
    reward: String,
}

impl Story {
    pub fn of(world: &World, id: &str) -> Story {
        let line = world.board(id).map(|board| board.story.clone());
        let boss = world.boss.id == id;
        Story {
            line: line.unwrap_or_default(),
            ending: if boss {
                world.ending.clone()
            } else {
                Vec::new()
            },
            reward: if boss {
                world.reward.clone()
            } else {
                String::new()
            },
        }
    }
}

/// A story beat, set like a magazine spread.
#[component]
pub fn Afterword(story: Story) -> impl IntoView {
    let paragraph = |class: &'static str, text: String| {
        (!text.is_empty()).then(|| view! { <p class=class>{text}</p> })
    };
    let ending = (!story.ending.is_empty()).then(|| {
        let paragraphs = (story.ending.into_iter())
            .map(|text| paragraph("ending", text))
            .collect_view();
        view! {
            <h2>"The end"</h2>
            {paragraphs}
        }
    });
    view! {
        <section class="story" aria-label="Story">
            {paragraph("beat", story.line)}
            {ending}
            {paragraph("reward", story.reward)}
        </section>
    }
}
