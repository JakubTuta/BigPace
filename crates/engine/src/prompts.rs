//! What each role is told, and the shape of its answer.

mod messages;
mod schema;
mod system;
mod text;

pub use self::messages::chat;
pub use self::messages::implementer_again;
pub use self::messages::memory;
pub use self::messages::new_project_plan;
pub use self::messages::new_project_questions;
pub use self::messages::planner;
pub use self::messages::resume;
pub use self::messages::review;
pub use self::messages::reviewer;
pub use self::messages::reviewer_again;
pub use self::messages::setup;
pub use self::messages::tester;
pub use self::messages::worker;
pub use self::schema::new_project_plan_schema;
pub use self::schema::new_project_questions_schema;
pub use self::schema::schema;
pub use self::system::instructions;
use self::text::areas_text;
pub(crate) use self::text::checks_text;
use self::text::documentation_text;
use self::text::feedback_text;
use self::text::handed_over;
use self::text::notes_text;
pub(crate) use self::text::plan_text;
pub(crate) use self::text::task_body;
use self::text::task_text;
use self::text::warnings_text;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Reach;
    use crate::models::Role;
    use crate::task::{Project, Size, Task};

    #[test]
    fn commands_are_said_to_be_offline_unless_the_project_is_trusted() {
        let mut reach = Reach::default();
        let told = |reach: &Reach| instructions(Role::Implementer, true, None, None, None, reach);
        assert!(told(&reach).contains("have no network"));
        reach.open_network = true;
        assert!(told(&reach).contains("allowed_domains"));
        assert!(!told(&reach).contains("have no network"));
        // a role without commands hears of neither
        let reading = instructions(Role::Setup, false, None, None, None, &reach);
        assert!(!reading.contains("allowed_domains"));
    }

    #[test]
    fn the_planner_is_told_the_risky_areas() {
        let task = Task::new(1, "p".into(), "t".into(), vec!["d".into()], Size::Normal);
        let project = Project {
            ..Project::example("p")
        };
        let told = planner(&task, &project, &["Payments".into()]);
        assert!(told.contains("Risky areas:\n- Payments\n"));
        assert!(!planner(&task, &project, &[]).contains("Risky areas"));
    }
}
