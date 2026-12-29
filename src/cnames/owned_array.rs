use super::allocator::FixedSiteNames;
use super::{NamePosition, NameRegistry};
use crate::reachability::ArrayNeeds;
use crate::types::{ArrayLeaf, ResolvedType};

/// 要素型によらず共通のメンバー名です。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ArrayMemberNames {
    /// `Source<T>` と `Array<T>` が制御構造体を指す。ヒープではヌル。
    pub control: String,
    /// 固定領域の先頭。
    pub base: String,
    /// 制御構造体では最大要素数、`Array<T>` では現在の容量。
    pub capacity: String,
    /// `fixed` から `finish` までの使用中フラグ。
    pub active: String,
    /// `create` から `free` までの、配列が領域を持つ間のフラグ。
    pub live: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ArrayElementNames {
    pub element: ResolvedType,
    /// 制御構造体の型名。
    pub control: String,
    /// 容量0のヒープの配列が指す静的な1要素。
    pub empty: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ArrayNames {
    pub members: Option<ArrayMemberNames>,
    /// 領域の初期化が受け取る、制御構造体へのポインターの仮引数。
    pub site: Option<String>,
    /// ヒープから得た領域を持つ局所変数。
    pub data: Option<String>,
    /// 伸長で要素を移す繰り返しの局所変数。
    pub index: Option<String>,
    pub elements: Vec<ArrayElementNames>,
    pub sites: Vec<FixedSiteNames>,
}

impl ArrayNames {
    pub(super) fn allocate(needs: &ArrayNeeds, registry: &mut NameRegistry) -> Self {
        use NamePosition::{BlockScope, FileScope, Member};
        let mut name =
            |suffix: &str, position| registry.allocate(&format!("cytlus_owned_{suffix}"), position);
        let on_heap = |leaf| {
            let mut elements = needs.elements.iter();
            elements.any(|needs| needs.uses(ArrayLeaf::Heap) && needs.uses(leaf))
        };
        Self {
            members: (!needs.elements.is_empty()).then(|| ArrayMemberNames {
                control: name("control", Member),
                base: name("base", Member),
                capacity: name("capacity", Member),
                active: name("active", Member),
                live: name("live", Member),
            }),
            data: (on_heap(ArrayLeaf::Create) || on_heap(ArrayLeaf::Resize))
                .then(|| name("data", BlockScope)),
            index: on_heap(ArrayLeaf::Resize).then(|| name("index", BlockScope)),
            site: (!needs.sites.is_empty()).then(|| name("site", BlockScope)),
            elements: needs
                .elements
                .iter()
                .enumerate()
                .map(|(index, needs)| ArrayElementNames {
                    element: needs.element.clone(),
                    control: name(&format!("control_{index}"), FileScope),
                    empty: (needs.uses(ArrayLeaf::Heap) && needs.uses(ArrayLeaf::Create))
                        .then(|| name(&format!("empty_{index}"), FileScope)),
                })
                .collect(),
            sites: needs
                .sites
                .iter()
                .enumerate()
                .map(|(index, &site)| FixedSiteNames {
                    site,
                    storage: name(&format!("storage_{index}"), FileScope),
                    control: name(&format!("state_{index}"), FileScope),
                })
                .collect(),
        }
    }
}
