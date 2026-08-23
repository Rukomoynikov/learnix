pub mod loader;
pub mod model;

pub use loader::Curriculum;
pub use model::{ExampleKind, ExampleResultMode, ExampleSpec, TaskKind, TaskSpec};
#[allow(unused_imports)]
pub use model::{Lesson, LessonAsset, TestCase};
