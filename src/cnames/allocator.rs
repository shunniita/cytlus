use super::{NamePosition, NameRegistry};
use crate::reachability::AllocNeeds;
use crate::semantic::FixedSite;
use crate::types::{AllocLeaf, AllocOperation, AllocType};

/// 固定領域1つの使用状況を持つ構造体の型名とメンバー名です。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AllocControlNames {
    pub ty: String,
    /// 専用のバイト列の先頭。
    pub base: String,
    pub capacity: String,
    /// 次に割り当てる位置。
    pub top: String,
    /// `fixed` から `finish` までの使用中フラグ。
    pub active: String,
    /// 正の長さのブロックの数。
    pub positive: String,
    /// 空を含む未解放のブロックの数。
    pub live: String,
}

/// `Block` のメンバー名です。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AllocBlockNames {
    pub data: String,
    pub len: String,
    /// 確保元の制御構造体を指す。ヒープではヌル。
    pub owner: String,
    pub start: String,
}

/// `alloc.fixed` を書いた1箇所の静的な記憶域です。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AllocSiteNames {
    pub site: FixedSite,
    /// 容量分のバイト配列。
    pub storage: String,
    /// `AllocControlNames::ty` のオブジェクト。
    pub control: String,
}

/// 補助関数と差し替える本体の引数・局所変数です。関数ごとに別スコープなので共有します。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AllocLocalNames {
    pub control: String,
    pub block: String,
    /// 要求された長さ。負の値も取る。
    pub requested: String,
    pub old_length: String,
    /// 検査後に符号なしの型へ変換した長さ。
    pub size: String,
    pub available: String,
    pub data: String,
    pub start: String,
    pub source: String,
    pub target: String,
    pub from: String,
    pub to: String,
    pub index: String,
    /// 補助関数の成否。
    pub succeeded: String,
    /// 差し替えた本体が返す値。
    pub result: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct AllocNames {
    pub control: Option<AllocControlNames>,
    pub block: Option<AllocBlockNames>,
    /// `Fixed` が制御構造体を指すメンバー。
    pub fixed_control: Option<String>,
    /// 状態を持たない `Heap` を標準 C で表す1バイトのメンバー。
    pub heap_dummy: Option<String>,
    /// 空のブロックが指す静的な1バイト。
    pub empty_byte: Option<String>,
    /// 既存のブロックを空の表現に変える補助関数。
    pub make_empty: Option<String>,
    /// 伸縮と解放の最初に確保元を照合して停止する補助関数。
    pub check_owner: Option<String>,
    /// 負の長さで停止する補助関数。伸縮では `check_owner` の後に呼ぶ。
    pub check_length: Option<String>,
    /// 新しく読めるバイトを0にする補助関数。
    pub zero: Option<String>,
    /// 固定領域の伸長で内容を移す補助関数。
    pub copy: Option<String>,
    pub fixed_init: Option<String>,
    pub fixed_finish: Option<String>,
    pub fixed_alloc: Option<String>,
    pub fixed_resize: Option<String>,
    pub fixed_free: Option<String>,
    pub heap_alloc: Option<String>,
    pub heap_resize: Option<String>,
    pub heap_free: Option<String>,
    pub sites: Vec<AllocSiteNames>,
    pub locals: Option<AllocLocalNames>,
}

impl AllocNames {
    pub(super) fn allocate(needs: &AllocNeeds, registry: &mut NameRegistry) -> Self {
        use AllocOperation::{Alloc, Free, Resize};
        use NamePosition::{BlockScope, FileScope, Member};
        let mut name =
            |suffix: &str, position| registry.allocate(&format!("cytlus_alloc_{suffix}"), position);
        let block = needs.types.contains(&AllocType::Block);
        let fixed = needs.types.contains(&AllocType::Fixed);
        let grows = needs.uses_operation(Alloc) || needs.uses_operation(Resize);
        let mut helper = |needed: bool, suffix: &str| needed.then(|| name(suffix, FileScope));
        let empty_byte = helper(needs.empty_byte(), "empty");
        let make_empty = helper(needs.empty_byte(), "make_empty");
        let check_owner = helper(
            needs.uses_operation(Resize) || needs.uses_operation(Free),
            "check_owner",
        );
        let check_length = helper(grows, "check_length");
        let zero = helper(grows, "zero");
        let copy = helper(needs.uses(AllocLeaf::Fixed(Resize)), "copy");
        let mut leaf = |leaf, suffix| helper(needs.uses(leaf), suffix);
        let fixed_init = leaf(AllocLeaf::FixedInit, "fixed_init");
        let fixed_finish = leaf(AllocLeaf::FixedFinish, "fixed_finish");
        let fixed_alloc = leaf(AllocLeaf::Fixed(Alloc), "fixed_alloc");
        let fixed_resize = leaf(AllocLeaf::Fixed(Resize), "fixed_resize");
        let fixed_free = leaf(AllocLeaf::Fixed(Free), "fixed_free");
        let heap_alloc = leaf(AllocLeaf::Heap(Alloc), "heap_alloc");
        let heap_resize = leaf(AllocLeaf::Heap(Resize), "heap_resize");
        let heap_free = leaf(AllocLeaf::Heap(Free), "heap_free");
        Self {
            control: (block || fixed).then(|| AllocControlNames {
                ty: name("control", FileScope),
                base: name("base", Member),
                capacity: name("capacity", Member),
                top: name("top", Member),
                active: name("active", Member),
                positive: name("positive", Member),
                live: name("live", Member),
            }),
            block: block.then(|| AllocBlockNames {
                data: name("block_data", Member),
                len: name("block_len", Member),
                owner: name("block_owner", Member),
                start: name("block_start", Member),
            }),
            fixed_control: fixed.then(|| name("fixed_control", Member)),
            heap_dummy: needs
                .types
                .contains(&AllocType::Heap)
                .then(|| name("heap_dummy", Member)),
            empty_byte,
            make_empty,
            check_owner,
            check_length,
            zero,
            copy,
            fixed_init,
            fixed_finish,
            fixed_alloc,
            fixed_resize,
            fixed_free,
            heap_alloc,
            heap_resize,
            heap_free,
            sites: needs
                .sites
                .iter()
                .enumerate()
                .map(|(index, &site)| AllocSiteNames {
                    site,
                    storage: name(&format!("storage_{index}"), FileScope),
                    control: name(&format!("state_{index}"), FileScope),
                })
                .collect(),
            locals: needs.trap().then(|| AllocLocalNames {
                control: name("owner", BlockScope),
                block: name("block", BlockScope),
                requested: name("requested", BlockScope),
                old_length: name("old_length", BlockScope),
                size: name("size", BlockScope),
                available: name("available", BlockScope),
                data: name("data", BlockScope),
                start: name("start", BlockScope),
                source: name("source", BlockScope),
                target: name("target", BlockScope),
                from: name("from", BlockScope),
                to: name("to", BlockScope),
                index: name("index", BlockScope),
                succeeded: name("succeeded", BlockScope),
                result: name("result", BlockScope),
            }),
        }
    }

    /// 専用の配置を生成するまで、同梱型を1バイトの構造体として出すためのメンバー名です。
    pub(crate) fn placeholder_member(&self, ty: AllocType) -> &str {
        match ty {
            AllocType::Block => self.block.as_ref().map(|names| &names.data),
            AllocType::Fixed => self.fixed_control.as_ref(),
            AllocType::Heap => self.heap_dummy.as_ref(),
        }
        .expect("a retained bundled type has member names")
    }
}
