# X12's sample, scored

A step is a value passed in a call's slot, into the param it becomes: *call* steps are a call C192 resolves to one fn, *maybe* steps count each fn of one resolved to several. Counts are raw, `right/claimed` for precision and `found/to find` for recall. Pooled rates weigh each stratum's units by its size over its draws, with 95% Wilson intervals over the effective sample size.

## By stratum

| Stratum | reef: size, drawn | reef: call P, maybe P, call R, maybe R | shoal: size, drawn | shoal: call P, maybe P, call R, maybe R |
|---|---:|---|---:|---|
| plain | 11637, 6 | 5/5, 6/10, 5/6, 6/6 | 18536, 6 | 6/6, 6/6, 6/6, 6/6 |
| ref-clone | 10230, 6 | 6/6, 6/6, 6/6, 6/6 | 13516, 6 | 6/6, 6/6, 6/6, 6/6 |
| field | 3674, 6 | 6/6, 6/6, 6/6, 6/6 | 4044, 6 | 5/5, 6/6, 5/6, 6/6 |
| struct | 1439, 6 | 6/6, 6/6, 6/6, 6/6 | 2563, 6 | 5/6, 5/6, 5/5, 5/5 |
| through | 523, 6 | 6/6, 6/6, 6/6, 6/6 | 909, 6 | 6/6, 6/6, 6/6, 6/6 |
| computed | 2738, 6 | -, -, 0/2, 0/2 | 6909, 6 | -, -, 0/1, 0/1 |
| receiver | 11519, 6 | 5/6, 5/6, 5/6, 5/6 | 20026, 6 | 4/4, 6/8, 4/6, 6/6 |
| receiver-not | 565, 6 | -, -, 0/2, 0/2 | 1850, 6 | -, -, 0/6, 0/6 |
| closure | 2799, 6 | 4/6, 4/6, 4/4, 4/4 | 6317, 6 | 4/6, 4/6, 4/4, 4/4 |
| closure-not | 1079, 6 | -, -, 0/4, 0/4 | 2082, 6 | -, -, -, - |
| let | 8552, 6 | 4/6, 4/6, 4/4, 4/4 | 15849, 6 | 6/6, 6/6, 6/6, 6/6 |
| let-not | 17311, 6 | -, -, 0/3, 0/3 | 33621, 6 | -, -, 0/3, 0/3 |
| macro | 6791, 6 | 5/5, 5/9, 5/5, 5/5 | 10026, 6 | 6/6, 6/6, 6/6, 6/6 |
| macro-not | 3319, 6 | -, -, 0/3, 0/3 | 6987, 6 | -, -, 0/2, 0/2 |
| returns-kept | 1814, 6 | 6/6, 6/6, 6/6, 6/6 | 3985, 6 | 6/6, 6/6, 6/6, 6/6 |
| returns-computed | 8753, 6 | -, -, -, - | 10440, 6 | -, -, -, - |

## The rule

A stratum is followed if its call steps are at least 90% precise on each repo whose sample claims any.

| Stratum | Call steps right | Verdict |
|---|---|---|
| plain | reef 5/5, shoal 6/6 | followed |
| ref-clone | reef 6/6, shoal 6/6 | followed |
| field | reef 6/6, shoal 5/5 | followed |
| struct | reef 6/6, shoal 5/6 | left out |
| through | reef 6/6, shoal 6/6 | followed |
| computed | reef -, shoal - | no step claimed |
| receiver | reef 5/6, shoal 4/4 | left out |
| receiver-not | reef -, shoal - | no step claimed |
| closure | reef 4/6, shoal 4/6 | left out |
| closure-not | reef -, shoal - | no step claimed |
| let | reef 4/6, shoal 6/6 | left out |
| let-not | reef -, shoal - | no step claimed |
| macro | reef 5/5, shoal 6/6 | followed |
| macro-not | reef -, shoal - | no step claimed |

Followed: plain, ref-clone, field, through, macro.

A stratum left out is drawn as maybe steps if it adds at least 15 points of recall, maybe steps counted, on a repo:

| Stratum | Recall gained | Verdict |
|---|---|---|
| struct | reef +2, shoal +2 | left out |
| receiver | reef +15, shoal +18 | drawn as maybe steps |
| closure | reef +3, shoal +4 | left out |
| let | reef +9, shoal +14 | left out |

Drawn as maybe steps: receiver.

## Pooled

| | reef precision | reef recall | shoal precision | shoal recall |
|---|---:|---:|---:|---:|
| Every stratum's call steps, as read | 89% (75-96) | 75% (60-86) | 97% (85-99) | 74% (58-85) |
| Every stratum's maybe steps, as read | 74% (54-87) | 78% (63-88) | 91% (76-97) | 80% (65-90) |
| The followed strata's call steps | 100% (84-100) | 46% (32-62) | 100% (84-100) | 42% (28-57) |
| Every step of the followed and maybe-drawn strata, maybe edges too | 74% (51-89) | 64% (48-77) | 91% (73-97) | 60% (45-74) |
| Given back by a return | 100% (61-100) | 100% (61-100) | 100% (61-100) | 100% (61-100) |

## C210's targets

Each rounded down to 5 points: the followed strata's call steps at least 95% precise on reef and 45% found, and 95% precise on shoal and 40% found; with the maybe-drawn strata's maybe steps, 60% and 60% found. A return gives its param back at least 95% and 95% precisely.
