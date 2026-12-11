//!   l / Enter   prefer left            r   prefer right
//!   m           no preference (coin flip, remembered)
//!   lt / lb     left tops / bottoms the rest of this pass
//!   rt / rb     same, for the right
//!   ol / or     open that item         q   quit (the session file stays,
//!                                          so the next run resumes it)

use anyhow::Result;

use crate::item::Item;
use crate::knowledge::Knowledge;
use crate::present::Presenter;
use crate::profile::Profile;
use crate::report::Ranked;
use crate::session::Session;
use crate::store::Store;

pub fn run(
    profile: &Profile,
    presenter: &mut dyn Presenter,
    items: &[Item],
    session: &mut Session,
    k: &mut Knowledge,
    store: &mut dyn Store,
) -> Result<Option<Vec<Ranked>>> {
    todo!()
}
