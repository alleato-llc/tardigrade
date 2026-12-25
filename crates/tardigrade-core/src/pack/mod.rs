//! Packing with UPX: what can be asked of it ([`options`]), the runs that
//! will happen or why not ([`plan`]), running them ([`upx`]), and reading
//! what UPX printed ([`outcome`]).

pub mod macho;
pub mod options;
pub mod outcome;
pub mod plan;
pub mod upx;

pub use options::{Group, Icons, Level, Method, Mode, Options, Output, Overlay, Switch, Tri};
pub use outcome::{Outcome, Sizes, Status};
pub use plan::{plan, Job};
pub use upx::Upx;
