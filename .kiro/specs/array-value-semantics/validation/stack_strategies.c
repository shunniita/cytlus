/* 一時変数の配置方式ごとのスタック使用量を比べる。-fstack-usage -c でコンパイルし、.su を読む。リンク・実行はしない。
   戻り値へ直接アクセスする base3 / whole3 は C99 の寿命制約に触れうる参照形で、生成Cの候補ではない。 */
typedef struct Big { int a[4096]; int x; } Big;
typedef struct W { int cyan_items[4096]; } W;
Big make(void);
int g(void);
/* baseline: current Cyan output, no temps (C99-unsafe only when a sequence point intervenes) */
int base3(void) { int s = 0; s += make().x; s += make().x; s += make().x; return s; }
/* design as written: distinct function-top temps per site */
int top3(void) { Big t0, t1, t2; int s = 0; s += (t0 = make(), t0.x); s += (t1 = make(), t1.x); s += (t2 = make(), t2.x); return s; }
/* shared slot across full expressions: one temp per (type, position within statement) */
int shared3(void) { Big t0; int s = 0; s += (t0 = make(), t0.x); s += (t0 = make(), t0.x); s += (t0 = make(), t0.x); return s; }
/* block-scoped temps per statement */
int block3(void) { int s = 0; { Big t; s += (t = make(), t.x); } { Big t; s += (t = make(), t.x); } { Big t; s += (t = make(), t.x); } return s; }
/* whole-value chain, no temp (safe: no intervening sequence point) */
int whole3(void) { int a = make().x; int b = make().x; int c = make().x; return a + b + c; }
/* two chains in one statement need two slots */
int two_in_one(void) { Big t0, t1; return (t0 = make(), t0.x) + (t1 = make(), t1.x); }
/* array-literal assignments: compound literal per statement */
int lit3(int v) { W xs; xs = (W){ { v } }; xs = (W){ { v + 1 } }; xs = (W){ { v + 2 } }; return xs.cyan_items[0]; }
/* compound literal per statement (design) */
int lit_cl(int v) { W xs; xs = (W){ { v } }; xs = (W){ { v + 1 } }; xs = (W){ { v + 2 } }; return xs.cyan_items[0]; }
/* compound literal inside a per-statement block */
int lit_block(int v) { W xs; { xs = (W){ { v } }; } { xs = (W){ { v + 1 } }; } { xs = (W){ { v + 2 } }; } return xs.cyan_items[0]; }
/* shared named temp, built elementwise then copied */
int lit_shared(int v) { W xs, tl = { { 0 } }; (tl.cyan_items[0] = v, xs = tl); (tl.cyan_items[0] = v + 1, xs = tl); (tl.cyan_items[0] = v + 2, xs = tl); return xs.cyan_items[0]; }
/* shared temp + per-statement block for call results */
int shared_block(void) { int s = 0; Big t0; { s += (t0 = make(), t0.x); } { s += (t0 = make(), t0.x); } { s += (t0 = make(), t0.x); } return s; }
