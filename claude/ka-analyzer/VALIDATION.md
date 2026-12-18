# ka_analyze_v3 validation (v2 prints, old analyzer's saved outputs)

Old = the saved RESULT_*.json written by ka_analyze.py; new = ka_analyze_v3.py on the same print.

| print | latency old/new | static GR max abs d (dB) | onset d (dB) | rel63 old/new (ms) | rel90 old/new (ms) | H2/H3 max abs d (dBc) | pink old/new (dB) | invalidated rows (new) |
|---|---|---|---|---|---|---|---|---|
| 1176LN_pass1 | 0/0 | 0.09 | +0.09 | 300.417/300.500 | 1300.333/1301.500 | 0.20/0.26 | -8.686/-8.686 | -12: old 12.90 / new INVALID; -9: old 14.59 / new INVALID |
| run3_ratio20 | 0/0 | 0.02 | +0.01 | 317.979/- | 1248.417/- | 0.24/0.15 | -7.408/-7.408 | - |
| run4_ratio12 | 0/0 | 0.03 | +0.02 | 330.146/332.000 | 1273.167/1279.000 | 0.24/0.08 | -8.149/-8.149 | - |
| run5_ratio8 | 0/0 | 0.08 | +0.05 | 333.458/335.000 | 1276.438/1281.500 | 0.15/0.26 | -8.317/-8.317 | -12: old 233.15 / new INVALID; -9: old 36.53 / new INVALID |
| run6_ratio4 | 0/0 | 0.09 | +0.12 | 336.896/339.500 | 1268.833/1282.000 | 0.18/0.25 | -8.654/-8.654 | - |
| run7_slot-bypass | 0/0 | 0.00 | - | 0.000/- | 0.000/- | 0.00/0.04 | -0.027/-0.027 | -3: old 69.88 / new INVALID; 0: old 2.91 / new INVALID |
| run8_aurora-loopback | 0/0 | 0.00 | - | 385.271/- | 721.667/- | 6.53/18.88 | -0.811/-0.811 | -3: old 40.37 / new INVALID; 0: old 3.66 / new INVALID |
| run9_release-max-stop | 0/0 | 0.09 | +17.27 | 157.875/159.500 | 1060.375/1063.000 | 0.18/0.18 | -7.486/-7.486 | -42: old 2.57 / new INVALID; -39: old 0.00 / new INVALID; -9: old 15.60 / new INVALID |
| run10_release-min-stop | 0/0 | 0.13 | +0.19 | 1207.417/1184.000 | 2229.479/2176.500 | 0.19/0.23 | -10.592/-10.592 | - |
| run11_release-max-stop_repeat | 0/0 | 0.09 | +0.08 | 157.854/159.500 | 1061.333/1063.500 | 0.18/0.18 | -7.463/-7.463 | - |
| SSLG1_run1 | 0/0 | 0.00 | +29.33 | 232.396/228.000 | 556.250/536.000 | 1.13/10.87 | -1.442/-1.442 | -39: old 3.96 / new INVALID; -36: old 0.00 / new INVALID |
| ManleyVMu1_run1 | 0/0 | 0.05 | +8.23 | 614.750/- | 1473.875/- | 1.33/4.76 | -5.753/-5.753 | -21: old 30.67 / new INVALID; -18: old 106.94 / new INVALID; -15: old 0.75 / new INVALID |
| LA2A1_run1 | 0/0 | 0.26 | +0.25 | 192.083/172.000 | 976.375/786.500 | 0.17/1.31 | 2.671/2.671 | - |
| TubeTechCL1B_run1_as-loaded | 0/0 | 0.17 | +0.05 | 35.979/0.000 | 1153.458/0.000 | 0.09/0.60 | 3.987/3.987 | - |
| TubeTechCL1B_run2_thresh-up | 0/0 | 0.11 | +0.32 | 84.208/84.000 | 312.708/301.000 | 0.57/0.36 | -2.652/-2.652 | - |
| LA2A2_run1_as-loaded | 0/0 | 0.26 | +24.38 | 232.438/- | 1192.938/- | 0.55/2.62 | 1.861/1.861 | -33: old 9.76 / new INVALID; -30: old -0.00 / new INVALID; 0: old 244.19 / new INVALID |
| LA2A2_run2_limit-mode | 0/0 | 0.23 | +33.63 | 234.458/149.500 | 1206.000/654.000 | 0.48/3.01 | 1.775/1.775 | -42: old 19.30 / new INVALID; -39: old 0.00 / new INVALID |
| SSLG1_run2_ratio-drag-no-effect | 0/0 | 0.00 | +0.00 | 232.396/228.000 | 556.208/536.000 | 1.47/8.32 | -1.440/-1.440 | - |
| 1176LN1_run1_as-loaded | 0/0 | 6.44 | -8.57 | 303.875/305.500 | 1301.875/1311.000 | 0.17/0.19 | -8.486/-8.486 | -48: old 0.00 / new INVALID; -45: old -6.43 / new INVALID |
| ManleyVMu1_run2_rerun | 0/0 | 0.04 | +0.17 | 661.917/622.000 | 1498.792/1386.000 | 0.19/1.78 | -5.706/-5.706 | - |
| UA2-1176_run1_ratio-ALL-knob | 0/0 | 0.14 | +24.81 | 24.167/27.125 | 49.083/51.646 | 8.21/7.71 | -6.867/-6.867 | -42: old 0.77 / new INVALID; -39: old 6.63 / new INVALID; -36: old -0.00 / new INVALID |
