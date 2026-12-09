use crate::{TargetProfile, creserved};

/// 停止の入口の本体を組み立てます。
///
/// hosted が呼ぶ標準ライブラリ関数を `creserved::RUNTIME_DEPENDENCIES` から取り出す形にしているのは、
/// 一覧が増えたときにここが分解パターン不一致でコンパイルできなくなるようにするためである。
/// freestanding は利用者の定義する handler を呼ぶ。handler が戻っても失敗後に処理を続けないよう、
/// handler の属性に頼らず無限ループで止める。
pub(super) fn trap_entry(name: &str, profile: TargetProfile) -> String {
    match profile {
        TargetProfile::Hosted => {
            let [dependency] = creserved::RUNTIME_DEPENDENCIES;
            format!("static void {name}(void) {{ {dependency}(); }}")
        }
        TargetProfile::Freestanding => {
            let handler = creserved::TRAP_HANDLER;
            format!(
                "void {handler}(void);\nstatic void {name}(void) {{ {handler}(); for (;;) {{}} }}"
            )
        }
    }
}
