# Captures needed for the analog-unit fit (hand to whoever runs Logic)

Signal: the same `capture_v2.wav` (108 s, 48 kHz) used for batch1–3, exported offline through
each plugin exactly like the earlier batches (`settings.csv` row per capture). One file per
row; name them `<unit>__<setting>.wav` and drop them in `refs/batch4/` with a settings.csv.

## A. Finishing the shipped units (taper + low-level fingerprints)

| Unit | Captures (name → settings) |
|---|---|
| UAD 1176LN revE | `uad_1176__4to1_in30` Input −30, `…_in12` Input −12, `…_in0` Input 0 — all 4:1, attack/release at the reference default (7) |
| UAD 1176LN revE | one capture per ratio button: `…_r4`, `…_r8`, `…_r12`, `…_r20`, `…_all` (Input −12) |
| noshige76 | same Input −30/−12/0 sweep at 4:1, plus `…_rel0` and `…_rel7` (fastest/slowest release at Input −12) |
| noshige2A | Peak Reduction 25 / 50 / 75 / 100 (Gain 0, Compress) |
| SKY SA-1A (already have default + thr −20) | Peak Reduction 50 / 100 |
| SSL-style bus comp (any G-Comp reference you own) | `…_auto_short` and `…_auto_long` are covered by the capture's own bursts — just the default settings with **Auto release**, Threshold −20, Ratio 4:1 |

## B. The new units (no reference captured yet)

| New unit | Capture the closest reference you have |
|---|---|
| KA-670 (vari-mu) | any vari-mu (ADT/Fairchild-style), default, plus Input higher/lower |
| KA-3A+ (LA-3A) | any LA-3A-style (UAD LA-3A, etc.), Peak Reduction 25/50/75/100 |
| KA-1B (CL 1B) | any CL1B-style optical, Gain Reduction 2/4/6/8 |

## C. EQ pass (all with a **+6 dB boost**, one capture per row)

- Pultec EQP-1A (any): LOW +6, LOW cut 0; HIGH +6, HIGH cut 0
- Purple 3 P-1 / Gold 6 (whichever you have): +6 on each band, one band per capture
- UAD 1073: +6 low shelf; +6 mid at 360 / 1.6k / 7.2k; +6 high shelf
- MORG 73: pair mode, "2" switch on, +6 low / +6 mid / +6 high

## D. What each capture buys us (metrics already implemented)

- static curve (threshold/knee/ratio) — `analyze.py`
- attack & release at 63/90 % per burst hold (program dependence) — `analyze.py`
- H2–H5 + THD at 100 Hz and 5 kHz, −24/−12/−6 (transformer/line-stage fit) — `metrics.py`
- aliased 2nd-harmonic spur at 8/12/15/18 kHz (A.2 target < −80 dBc) — `metrics.py`
- sweep FR in three bands — `metrics.py`
