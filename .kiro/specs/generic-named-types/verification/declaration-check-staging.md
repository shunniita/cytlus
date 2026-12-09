# 宣言検査と具体型検査の段階

Task 3.1の非依存検査の表現を限定して明確にした。要件6.1と設計の最終挙動は変更しない。

既存のmove配列検査はResolvedTypeとmove分類を必要とする。Task 3.1は名前・arity・公開型・重複・配列長・Unit/refなどsymbolic段階で判定できる禁止を扱い、具体schemaが必要な閉じた型式はTask 4.1/4.2へ渡す。閉じたApplyだけでなくArray全体、source Span、field/payload/argument位置を保持する。未使用templateの`[MoveType; 1]`も後段のseedから落とさない。

この分担は設計のBuild and Freeze Contract、Ownership and Type Restrictions、Task 4.1のclosed型式収集、4.2のresolved配列検査に対応する。具体化処理をTask 3.1へ重ねて作らず、最終の未使用template検査を省略もしない。

別担当`/root/generic_design_integration`は保持contextのread-only調査で既存sourceと条項を確認した。要件・設計は不変、tasksのこの2箇条だけが審査対象。正式human承認は保留。

- Scoped review: GO
- tasks SHA-256 (completed checkboxes normalized): `3d3e182c1b01a5518c102110b1ed148f7e880fcdbfb9c7eef6d6d49a6b305103`
- requirements/design: unchanged.
