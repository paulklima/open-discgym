# Research

> Collected via web search. Anything not individually checked is marked **[unverified]**. Before using a repository, take a quick look to confirm it is what is described here.
>
> This project is not affiliated with the manufacturer. "MFT" and "Challenge Disc" are used only to describe the hardware.

## 1. What the vendor software offers (public sources)

- **Structure:** coordination test · training programmes · games · test evaluation. The older USB version "Coordi" (CD) had an entry test, a warm-up programme, coordination training in 5 levels and 6 games; the entry test sets the level. ([Sportona](https://www.sportona.de/product_info.php/info/p1048_MFT-Challenge-Disc-inkl--Software-CD.html), [Zimmer shop](https://shop.zimmer.de/funktionelles-training/balancetraining-koordination/680/mft-challenge-disc-schnelltest-am-pc))
- **6 games:** Ping-Pong, Cross, Butterfly, Football (goalkeeper controlled by shifting weight left/right), ski race, car race (tilt forward = accelerate). Depending on the game, the forward/backward axis, the left/right axis, or both. **[unverified]** (the source was a mirror page; challenge-disc.com has an expired certificate)
- **Tests:** two-legged and single-leg with left/right comparison, norm values; overall score from a dynamic and a static part. ([MFT Digital](https://www.mft-bodyteamwork.com/en/mftdigital), [study on 12–15-year-olds](https://doi.org/10.4236/ape.2024.141002))
- Software and manuals: [MFT Support](https://www.mft-bodyteamwork.com/en/support)

## 2. Open-source references

There is no known project for **this** board (`17b5:0010`); `usb.ids` only lists the name ([DeviceHunt](https://devicehunt.com/view/type/usb/vendor/17B5)).

| Project | What | Use here |
|---|---|---|
| [jmahmood/bbev](https://github.com/jmahmood/bbev) | Wii Balance Board via `hid-wiimote`/evdev | structure of an evdev reader |
| [dennishilk/Body2Bits](https://github.com/dennishilk/Body2Bits) | Linux games with the Wii Balance Board, including Neverball-Fit with dead zone/calibration **[unverified]** | game integration |
| [dvdhrm/xwiimote](https://github.com/dvdhrm/xwiimote) | Wii Remote/Balance Board library for Linux | reference |
| [lshachar/WiiBalanceWalker](https://github.com/lshachar/WiiBalanceWalker) | board → virtual joystick (Windows/vJoy) | axis mapping, dead zone |
| [naruncheng/ankle-rehab](https://github.com/naruncheng/ankle-rehab) | ESP32 + MPU6050 on a balance board, browser dashboard, left/right metrics **[unverified]** | closest to the training use case |
| [DanteDeketele/SlimeBalancer](https://github.com/DanteDeketele/SlimeBalancer) | wobble board + Unity games (ski, snake) **[unverified]** | game ideas |
| [python-evdev, UInput](https://python-evdev.readthedocs.io/en/latest/tutorial.html) | virtual input device on Linux | joystick mode |

Guides on reverse engineering USB HID on Linux: [popovicu.com](https://popovicu.com/posts/how-to-reverse-engineer-usb-hid-on-linux/) · [pyrfidhid wiki](https://github.com/charlysan/pyrfidhid/wiki/Reverse-Engineering-A-USB-HID-RFID-Reader-Writer) · [example with Wine/uhid](https://github.com/nikakoy131/audiobeat-octapro-8-2-reverse)

## 3. Existing games that work well with 2-axis tilt

- **Neverball** — you tilt the playing field, exactly the board's movement. Joystick axes in `neverballrc` (`joystick_axis_x0`, `joystick_axis_y0`, `joystick_response`); do not map a third axis, otherwise the camera rotates. ([manual](https://github.com/Neverball/neverball/blob/master/doc/manual.txt), [Debian wiki](https://wiki.debian.org/Games/Neverball))
- **Neverputt** — calmer, small targeted movements.
- **Extreme Tux Racer** (steer left/right) and **SuperTuxKart** (steer + forward/backward for throttle/brake) — correspond to the vendor's ski and car-race games. **[unverified]** how well joystick calibration works there.

## 4. Measuring instead of playing

- **Sway metrics** (from posturography, where they apply to the centre of pressure): total/anterior-posterior/medio-lateral path length, mean velocity, area of the 95 % ellipse, principal direction. Overview with open code: [Quijoux et al. 2021, Physiol Rep](http://www.laurentoudre.fr/publis/PhyRep-21.pdf). On a tilt board it is the tilt angle instead of the pressure point — an analogy, not validated.
- **Posturomed:** platform travel in mm, failed attempts, score in single-leg stance. ([Boeer 2010](https://www.researchgate.net/publication/41944965_Reliability_of_a_Measurement_Technique_to_Characterise_Standing_Properties_and_to_Quantify_Balance_Capabilities_of_Healthy_Subjects_on_an_Unstable_Oscillatory_Platform_Posturomed))
- **Sensamove MiniBoard:** range of motion with symmetry, static balance on a target, proprioception (cursor hidden), reaction time. ([Sensamove PDF](https://www.sensamove.com/wp-content/uploads/2016/04/Download-PDF-1.pdf))
- **Literature on rehabilitation** (overview only, not a recommendation):
  - Cochrane review on rehabilitation after lower-limb fracture: [Lewis et al. 2024, CD005595](https://pmc.ncbi.nlm.nih.gov/articles/PMC11418975/) — balance training is only assessed there as part of exercise programmes.
  - Wii Fit feasibility after lower-extremity fractures, 18 patients, no adverse effects: [Physiotherapy](https://www.sciencedirect.com/science/article/abs/pii/S0031940615037876) **[unverified]**
  - After a sprain, Wii Fit was equivalent to, not better than, physiotherapy: [Punt et al. 2016](https://onlinelibrary.wiley.com/doi/10.1111/sms.12509)
  - Chronic instability: wobble board better than resistance band: [PubMed 27632874](https://pubmed.ncbi.nlm.nih.gov/27632874/) **[unverified]**

## 5. Ideas for own modes

| Mode | What | Metrics |
|---|---|---|
| Hold still | keep the dot inside the target for 30 s, two-legged/single-leg | time on target, path length, mean velocity, ellipse area; left vs. right |
| Blind | cursor disappears after 5 s | deviation from target (proprioception) |
| Limits | largest controlled tilt in 8 directions | range per direction, symmetry |
| Reaction | target appears at random | reaction time, time to target, overshoot |
| Follow the track | trace a sine or figure-eight path | mean distance per axis |
| History | every session as CSV | trend chart for the physiotherapist/coach |
| Joystick | uinput device | Neverball & co.; dead zone, sensitivity, clamping |

---

> **Sections 6–11** come from two additional research rounds.
>
> - **(verified)**: the primary source (full text or abstract) was read.
> - **[unverified]**: the information comes only from search results, retailer pages or secondary sources.

## 6. Other manufacturers and systems

| System | Software | Rough price |
|---|---|---|
| **MFT Challenge Disc 2.0 / Digital** (BLE, successor of the USB board supported here) | Bodyteamwork app: bilateral and unilateral tests with norm values, left/right comparison, 3–5 training levels, 6 games, leaderboard, PDF. No therapist portal, no export other than PDF ([MFT Digital](https://www.mft-bodyteamwork.com/en/mftdigital), verified) | approx. €200–350 [unverified] |
| ↳ Criticism of MFT | exercises only 10–15 s, unreliable BLE pairing, app and games dated ([Galaxus practice test](https://www.galaxus.de/de/page/wie-sich-die-mft-challenge-disc-20-in-der-physio-praxis-schlaegt-16422), [reviews](https://www.galaxus.ch/de/s3/product/ratings/mft-challenge-disc-20-gleichgewichtstrainer-5765082)) [unverified] | |
| **TOGU** Challenge Disc 2.0, Powerball, Dynair with BalanceSensor | free app, initial test score, levels ([TOGU](https://www.togu.de/en/blog/balancesensor-the-intelligent-digital-coordination-and-balance-training), verified) | disc €349.90 (verified) |
| **Sensamove / Sensbalance MiniBoard** | 18 therapy games, archive, NMC test modules (static with/without vision, dynamic in several directions), runs locally on the PC ([Healthlink PDF](https://www.healthlinkholdings.com/site/assets/files/1667/miniboard.pdf)) [unverified]. **Score reliability very poor in one study, ICC 0.01–0.25** ([Zenodo](https://zenodo.org/records/16932926)) [unverified] | – |
| **Tyromotion TYMO** | tiltable force plate, 2-min assessment (eyes open/closed, firm/soft), biofeedback games ([Tyromotion](https://tyromotion.com/en/products/tymo/), verified) | on request |
| **Kinvent K-Plates** | over 100 tests, games scaled to % of one's own maximum, patient app for remote rehabilitation, data export ([Kinvent](https://kinvent.com/software/), verified) | licence |
| **Biodex Balance System SD** | tilt platform up to 20°, tests: Postural Stability, LOS, Fall Risk, m-CTSIB, norm values, history ([manual](https://documents.cdn.ifixit.com/iSCjaRyY2AAEolcn.pdf)) [unverified] | approx. $19,900 [unverified] |
| **TecnoBody ProKin** | electronic tilt platform ±15°, tests: LOS, Romberg, BESS, games. **Trunk inclinometer against compensation** ([spec](https://www.reflex-o.com.sg/pdf/tecnobody_prokin252_spec.pdf)) [unverified] | approx. $15,600 [unverified] |
| **Huber 360 (LPG)** | motorised platform, 7 reference tests, remote monitoring ([MedicalExpo](https://www.medicalexpo.com/prod/lpg-systems/product-86405-926237.html)) [unverified] | clinical |
| **Bertec Prime IVR**, **Virtualis** | posturography or VR with training scenes ([Bertec](https://www.bertec.com/products/prime-ivr), [Interacoustics](https://interacoustics.com/products/balance-testing-equipment/balancevr)) [unverified]. NeuroCom is being discontinued; SOT values do not transfer to Bertec ([Gait Posture 2025](https://www.sciencedirect.com/science/article/pii/S0966636225002309)) [unverified] | clinical |
| **Fitterfirst BoBo** | BLE sensor for any board, 14–15 games. Pro: protocols, per-patient movement limits, compliance tracking ([Optimum Supply](https://optimumsupply.ca/collections/fitterfirst/products/bobo-pro)) [unverified] | Pro approx. CAD 1,200 |
| **GoBalance (Particula)**, Delora and others | 12–18 app games, streaks, multiplayer. No measurement depth ([Particula](https://particula-tech.com/products/gobalance-sport)) [unverified] | approx. $125–160 |

**Patterns:**
- **Consumer devices:** score, levels, games, leaderboard.
- **Clinical devices:** standardised tests (LOS, Romberg/CTSIB, single-leg stance), progress reports, limits set by the therapist.
- **Open raw-data export and documented measurement protocols** are offered by hardly any of them.
- **Criticism** is almost always aimed at connectivity, usability and exercises that are too short, not at the sensors.

## 7. Evidence: PC- and game-based balance training

| Study | Design | Result |
|---|---|---|
| [García-Sánchez 2025, Eur J Phys Rehabil Med](https://pmc.ncbi.nlm.nih.gov/articles/PMC12410587/) (verified) | meta-analysis, 12 RCTs, n = 555, chronic instability, mostly Wii Fit | function SMD 0.86, static balance SMD 1.6, dynamic SMD 0.81 versus conventional or no training. Moderate quality (PEDro 5.8). Adherence not measured |
| [Wang 2025, BMC SSMR](https://pmc.ncbi.nlm.nih.gov/articles/PMC11984011/) (verified) | 10 studies, visual feedback for instability | FAAM and SEBT improved. Control groups often weaker, paper partly inconsistent |
| [Rüth 2023, Front Psychol](https://www.frontiersin.org/journals/psychology/articles/10.3389/fpsyg.2023.1155569/full) (verified) | 20 RCTs, commercial exergames unsupervised at home | adherence mostly high to moderate. Side effects only mild to moderate (pain) |
| [Fitzgerald 2010, JOSPT](https://pubmed.ncbi.nlm.nih.gov/20044704/) (verified) | RCT, same wobble-board training with and without a game | **Same effect, more enjoyment with the game** |
| [Chuadthong 2023, JMIR Serious Games](https://pubmed.ncbi.nlm.nih.gov/38235982/) (verified) | RCT, n = 60, home exergames for chronic instability (CAI) | better single-leg stance and more motivation than a classic programme |
| [Turhan & Öztürk 2025, JMPT](https://pubmed.ncbi.nlm.nih.gov/41186546/) (verified) | RCT, n = 40, wobble-board exergame for 4 weeks | advantage in time-in-balance and fear of movement. SEBT and FAAM without difference |
| [Punt 2016](https://pubmed.ncbi.nlm.nih.gov/26076737/) (verified) | n = 90 after a sprain, Wii Fit at home | as good as physiotherapy and as no treatment |
| [Sepasgozar 2024, PLoS One](https://pmc.ncbi.nlm.nih.gov/articles/PMC11649137/) (verified) | Wii Balance Board versus conventional, CAI, n = 34 | both improved, exergame better in the ML stability index |
| [Kümmel 2016, Sports Med](https://pubmed.ncbi.nlm.nih.gov/26993132/) (verified) | meta-analysis on specificity | trained task SMD 0.79. **Practically no transfer** to untrained tasks |
| [Rizzato 2025, J Appl Physiol](https://pubmed.ncbi.nlm.nih.gov/39992961/) (verified) | 4 weeks of wobble board | improves board performance, little transfer to unexpected perturbations |
| [Eost-Telling 2026, JMIR Aging](https://pmc.ncbi.nlm.nih.gov/articles/PMC13427072/) (verified) | 9 RCTs, fall prevention in older adults (peripheral) | fewer fallers (RR 0.75), no serious adverse events |
| After fracture | registered only: [NCT07906002](https://clinicaltrials.gov/study/NCT07906002) [unverified] | exergaming after fracture is **barely studied** |

**Conclusion:**
- Exergames work about as well as conventional balance training. The documented added benefit is **enjoyment and motivation**.
- Safety in the studies was good, but most were supervised at first.
- Training on the board mainly makes you better **on the board**.

## 8. Design principles for training games

- **The therapist sets goals and parameters, the game implements them.** Feedback to the physiotherapist/coach, performance against one's own baseline, breaks, avoid overload, onboarding, something to hold on to (chair, wall) ([Lorenz 2024, Front VR](https://www.frontiersin.org/journals/virtual-reality/articles/10.3389/frvir.2024.1340072/full), verified; [JMIR Hum Factors 2025](https://humanfactors.jmir.org/2025/1/e67336/PDF) [unverified])
- **Rehabilitation games with a development framework:** 88 % use feedback, 63 % adapt the difficulty. Progress measurement is often missing ([Ambros-Antemate 2021](https://pmc.ncbi.nlm.nih.gov/articles/PMC8663647/), verified)
- **OPTIMAL theory:** enhanced expectancies, autonomy (choice) and external focus promote learning ([Wulf & Lewthwaite 2016](https://pubmed.ncbi.nlm.nih.gov/26833314/), verified). An **external focus**, i.e. on an object rather than on the body, helps especially on unstable surfaces ([Wulf 2013](https://gwulf.faculty.unlv.edu/wp-content/uploads/2018/11/Wulf_AF_review_2013.pdf)) [unverified]
- **Self-determination theory:** self-chosen difficulty strengthens autonomy more than hidden adaptation ([arXiv 2012.03309](https://arxiv.org/pdf/2012.03309)) [unverified]
- **Feedback frequency:** whether less frequent feedback is better (guidance hypothesis) is contradictory in the literature ([Psych Sport Exerc](https://www.sciencedirect.com/science/article/abs/pii/S1469029222000334)) [unverified]. Therefore build it as an option.
- **Feedback channels:**
  - audio: pitch rises above a threshold, e.g. from 200 to 1200 Hz ([Picerno 2026](https://www.mdpi.com/2073-8994/18/10/1707), verified)
  - audio-haptic: [Fwobble](https://www.researchgate.net/publication/260676302_Poster_The_Fwobble_Continuous_audio-haptic_feedback_for_balance_control) [unverified]
- **Compensation:** a 2-axis board does not see evasive movements of the hips, trunk and arms. TecnoBody uses a trunk sensor for this.

## 9. Metrics and their quality (tilt board, inclination sensor)

| Metric | Evidence |
|---|---|
| **SD or RMS of the tilt angle**, especially medio-lateral | single-leg stance 20 s: 1.5° with instability vs. 1.1° in controls, ICC 0.87 ([Laessoe 2019](https://pubmed.ncbi.nlm.nih.gov/30554122/), verified). RMS ML/AP, time above threshold, correction time ([Picerno 2026](https://www.mdpi.com/2073-8994/18/10/1707), verified) |
| **Time in the target zone** | 3× 30 s per leg, distinguishes the affected from the unaffected leg with AUC 0.80 ([Fusco 2019](https://pubmed.ncbi.nlm.nih.gov/30579039/), [Fusco 2020](https://pubmed.ncbi.nlm.nih.gov/29481451/), verified) |
| **Time within ±5° / ±10°, integral of the angle** | ICC within a session 0.89–0.95, between sessions 0.66–0.85 ([Rizzato 2023](https://pmc.ncbi.nlm.nih.gov/articles/PMC9821791/), verified) |
| **Time at the edge, edge contacts** | ICC 0.71, MDC 5 percentage points ([Williams & Bentman 2014](https://pubmed.ncbi.nlm.nih.gov/24119716/), verified; [corrigendum](https://pubmed.ncbi.nlm.nih.gov/28153457/)) |
| Path length, mean velocity | transferred from COP posturography: average at least 90 s or 3–5 repetitions ([Ruhe 2010](https://pubmed.ncbi.nlm.nih.gov/20947353/), verified). Depends on sample rate and filter |
| Hurst exponent and other non-linear measures | unreliable, ICC 0.19–0.45 ([Ann Biomed Eng 2025](https://pubmed.ncbi.nlm.nih.gov/41483110/)) [unverified] |
| Hardest level reached as a progress marker | unsuitable, large MDC and familiarisation effect ([Cug & Wikstrom 2014](https://pubmed.ncbi.nlm.nih.gov/24790494/), verified) |

**Ellipse:** the area Quijoux calls a "confidence ellipse" is actually a prediction ellipse ([PMC9413867](https://pmc.ncbi.nlm.nih.gov/articles/PMC9413867/)) [unverified]. When implementing it, fix and document the definition.

## 10. Open source and open data (supplement to section 2)

| | |
|---|---|
| [rengglian/WobbleHero](https://github.com/rengglian/WobbleHero) (verified) | Godot 4, IMU wobble board, 10 games (marble, labyrinth, lunar lander, sumo, slalom …). **No licence**, so only a source of ideas |
| [naruncheng/ankle-rehab](https://github.com/naruncheng/ankle-rehab) (verified) | ESP32 + 3× MPU6050. Metrics: peak tilt after perturbation, time to stability, asymmetry (L−R)/mean. No licence |
| [The-Balance-Toolkit-Apps](https://github.com/AndreiaValente/The-Balance-Toolkit-Apps) (verified) | Wii Balance Board → Rust/Tauri → Lab Streaming Layer. Templates for eyes open/closed, single-leg stance, TUG |
| [BMClab/ihds_balance](https://github.com/BMClab/ihds_balance) (verified) | MIT, Python. 26 balance datasets, over 40 sway features; board angle is planned as a modality. Very young |
| [Jythen/code_descriptors_postural_control](https://github.com/Jythen/code_descriptors_postural_control) (verified) | MIT, Quijoux metrics in Python, hardly documented |
| [PhysioNet HBEDB](https://physionet.org/physiobank/database/hbedb/) [unverified] | 163 subjects, COP data. For testing own metric implementations |
| [openbalance](https://pypi.org/project/openbalance/0.1.9/) [unverified] | device-independent posturography. Shows that different area formulas give different values |

## 11. Conclusions for this software

1. **A game means motivation, not effect.** Say so in the wording.
2. **Strictly separate measuring and playing.** Trend values come only from a fixed, versioned measurement protocol: duration, leg, eyes, trials. Discard familiarisation trials, average several trials.
   - How open-discgym applies this without prescribing training: the conditions of each recording are stored as structured, optional fields, and the history compares only recordings with identical conditions ([`roadmap.md`](roadmap.md), M3/M4).
3. **Metrics with evidence for tilt boards:**
   - SD/RMS of the angle per axis
   - time in the target zone
   - time at the stop and edge contacts (the USB board: about ±11°)
   - path length and mean angular velocity

   Document formulas, filters and sample rate.
4. **Determine the personal measurement error (SEM/MDC)** and show it as a band in the history. Changes within the band are not progress.
5. **State task specificity openly:** better on the board ≠ better in everyday life.
6. **Left/right comparison without norm values.**
7. **Parameters for the physiotherapist/coach as a configuration file.** The software does not suggest training content.
8. **Report for the physiotherapist/coach:** PDF/HTML plus raw CSV. Data stays local; sharing it is up to the user.
9. **Autonomy and external focus:**
   - game and order selectable
   - difficulty selectable or visibly adaptive
   - show personal bests
   - "ball into the target" rather than "keep the knee straight"
10. **Feedback frequency and hiding the cursor as options.**
11. **Safety in the interface:** reminder to have something to hold on to, breaks, abort with a single key. State the limits: the board cannot see compensation.
12. **Store device, firmware and calibration with every session.** Values are only comparable with themselves.
13. **The added value compared with the vendor app** is open raw data, clean measurement protocols and an honest history, not even more games.

Values from this software are personal trend values, not norms and not diagnoses. It is training software, not a medical device.

## 12. Similar boards, open software and joystick bridges (research round, 2026-12-13)

**Software for this board (`17b5:0010`):** no third-party or open-source software and no published protocol analysis was found (GitHub, web, forums, Linux kernel sources). The ID only appears in the USB ID registry as "Lunatone MFT Sensor" ([usb-ids](https://usb-ids.gowdy.us/read/UD?restrict=1%3Fsort%3Dname), [devicehunt](https://devicehunt.com/view/type/usb/vendor/17B5)). The vendor's current software and apps are on its [support page](https://www.mft-bodyteamwork.com/en/support); whether they support the older USB sensor is [unverified].

**Other sensor boards:**

| Product | Sensor, connection | Status | Open software / protocol |
|---|---|---|---|
| BoBo Wobbly / Home 2.0 (Fitterfirst) | accelerometer, BLE [unverified] | current | BLE service and packet layout documented by [Wobblepad-Adapter](https://github.com/Ceratops-Code/Wobblepad-Adapter) (Apache-2.0, archived 2026-11) (verified) |
| Dr. Wolff Balance-check 636 | removable sensor, PC software ([bodymedia](https://www.bodymedia.de/news/dr-wolff-balance-check-636-testet-stabilitaet/)) [unverified] | unclear | none found |
| Posturomed + MicroSwing (Haider Bioswing) | measuring electronics on an oscillating platform ([bioswing](https://bioswing.de/en/trainingssysteme/produkte/balance-test/)) [unverified] | current | none found |
| SMARTwobble (UK) | 15 Hz tilt sensor, wireless, games and "board as joystick" ([New Atlas](https://newatlas.com/smartwobble-interactive-wobbleboard/26050/)) [unverified] | probably inactive | none found |
| TiltaGo | BLE tilt sensor ([Google Play](https://play.google.com/store/apps/details?id=com.cy.BalanceBoard&hl=en_US)) [unverified] | current | none found |
| Kinvent | BLE | current | observed BLE commands in [kine-capteurs](https://github.com/laguinch/kine-capteurs) (no licence) [unverified] |
| 3dRudder (foot controller) | tilt platform, enumerates as a standard joystick ([TechFuturae](https://www.techfuturae.com/vr/accessories/3drudder/)) | company reportedly closed in 2026 [unverified] | official SDKs, MIT ([3dRudder-js](https://github.com/3DRudder/3dRudder-js)) |
| ICAROS | BLE controller | current | official BSD-3 BLE middleware ([gitlab](https://gitlab.com/icaros/controller)) (verified) |

Nothing open was found for TOGU BalanceSensor, MFT Challenge Disc 2.0, GoBalance, Delora, TYMO or Sensbalance.

**Open projects useful as inspiration** (concepts only; respect their licences):

| Project | What | Licence |
|---|---|---|
| [Snafulator/wii-stomp](https://github.com/Snafulator/wii-stomp) | Wii Balance Board → uinput Xbox 360 pad or keyboard/mouse; rest calibration with settling time, dead zone, hysteresis, JSON profiles, replayable recordings | GPL-3.0 |
| [Wobblepad-Adapter](https://github.com/Ceratops-Code/Wobblepad-Adapter) | BoBo board → Android gamepad (UHID); 5-pose calibration, smoothing, dead zone; Windows only via SendInput keys | Apache-2.0 |
| [playAbilityTech/openrudder](https://github.com/playAbilityTech/openrudder) (MoveStick) | DIY IMU on a wobble board → USB HID gamepad, web configuration | MIT per README [unverified] |
| [jgeumlek/WiimoteGlue](https://github.com/jgeumlek/WiimoteGlue) | uinput virtual gamepads incl. Wii Balance Board | MIT |
| [lakshveerrao/smart-board](https://github.com/lakshveerrao/smart-board) | ESP32 + MPU6050 board → BLE keyboard, CSV stream | MIT |
| [Yamakaky/joy](https://github.com/Yamakaky/joy) | Rust Joy-Con/Ring-Con protocol and virtual pad | MIT |

**Lessons:**
- **Proven pipeline for joystick mode:** rest calibration (with settling) → per-axis scaling → dead zone + hysteresis + smoothing → mapping profile → replayable recordings.
- **Joystick backend:**
  - Linux: uinput with an Xbox 360 identity works with Steam Input and most games.
  - Windows: ViGEmBus is retired but still works; vJoy is DirectInput only and barely maintained; newer options exist (VIIPER, libvirtualhid) ([Coda](https://coda-apps.com/guides/what-is-vigembus), [LizardByte](https://app.lizardbyte.dev/2026-08-16-introducing-libvirtualhid-and-virtual-hid-driver/?lng=en-US)) [unverified]. Simplest fallback: keyboard events via SendInput, which some games ignore.
- **Standard interfaces outlive vendors:** devices that enumerate as a plain gamepad (3dRudder, Cybershoes) stayed usable after support ended. Open protocol documentation plus a permissive licence is the lasting value.
- **Niche:** no open software was found for any therapy-grade wobble board (MFT, TOGU, Sensamove, Dr. Wolff, Bioswing).

## 13. Feature ideas from comparable products (research round, 2026-12-13)

Ideas only, described generically. No vendor graphics, texts, game designs or score formulas. Rated for our scope (live view, recording and analysis, games, joystick).

| Area | Idea | Seen at | Use |
|---|---|---|---|
| Live view | dot in a target circle; optional 3D board that follows the real board; degree readout and report rate | [BoBo review](https://singletrackworld.com/tech/2021/02/bobo-balance-home-interactive-balance-training/), [WobbleHero](https://github.com/rengglian/WobbleHero) (verified) | ★★★ |
| Live view | movement trace / replay of a run | BoBo review (verified) | ★★★ |
| Live view | spectrum view (expert, optional) | Dr. Wolff [unverified] | ★★ |
| Recording | start/stop by hotkey, raw CSV always free; works offline, data local | WobbleHero, [BoBo review](https://bangedupbills.com/2022/05/31/reviewing-bobo-home-bobo-pro-2-0/) (verified); Kinvent paywalls CSV [unverified] | ★★★ |
| Analysis | path length, mean velocity, range per axis, time in zone; direction comparison as plain data | TYMO, BoBo [partly unverified] | ★★★ |
| Analysis | local PDF summary, archive with trend over time | MFT, Kinvent, Sensamove [unverified] | ★★ |
| Games | tilt maze / ball table, gate runner or slalom, lander/pinball physics; **use both axes** | WobbleHero, GoBalance (verified), Wii Fit | ★★★ |
| Games | difficulty via zone size and speed; seeded courses with a local leaderboard | WobbleHero (verified), TYMO [unverified] | ★★★ |
| Games | calm mode (no flashing, sound off, reduced motion) | TYMO trial [unverified] | ★★★ |
| Games | up to 4 players taking turns on one board | [GoBalance](https://apps.apple.com/us/app/gobalance/id6478463324) (verified) | ★★ |
| Joystick | virtual gamepad and/or keys; dead zone, sensitivity per direction, invert, hysteresis, response curve; JSON profile per game; pause switch for the mapping | [wii-stomp](https://github.com/Snafulator/wii-stomp), [WobblePad](https://github.com/Ceratops-Code/WobblePad) (verified); 3dRudder [unverified] | ★★★ |
| Usability | one-key zero; calibration preview (old → new) confirmed before saving; keyboard/replay fallback without a board | WobbleHero, wii-stomp (verified) | ★★★ |
| Usability | local user profiles; clean reconnect with a clear device status | BoBo reviews (verified) | ★★★ |
| Motivation | personal bests per day/week/month; unlockable games only as an option | GoBalance (verified), Wii Fit | ★★★ / ★ |

**Out of scope** (seen at competitors): training programmes and plans, norm-based tests and weak-point reports, joint-specific rehab routines, camera trainers, diagnostic posturography, patient databases, AI insights, paid workout content, cloud accounts.

**User complaints to avoid:** app cannot be closed after the board disconnects; no user profiles; no history (only screenshots); results not viewable without the board; games that misbehave (test against recordings); few repetitive games and motion sickness; games using only one axis; small screens; results screens that look interactive but are not; too sensitive at rest (accidental input); paywalled export.

## 14. Fitness platforms: tracking recordings there (research round, 2026-12-13)

**Question:** can a desktop app without a server or account put recordings into Garmin, Google, Apple, OnePlus and similar platforms?

| Platform | Write API usable by an open desktop app? | Manual file import |
|---|---|---|
| Garmin Connect | no: activity API is export-only, write APIs need a business partnership ([overview](https://developer.garmin.com/gc-developer-program/overview/), verified) | **yes, FIT/TCX/GPX** in the web UI [unverified] |
| Google Health API (Fitbit Web API shut down 2026-11) | technically yes (`exercise` data points), but public apps need verification and a security review ([workouts](https://developers.google.com/health/data-types/workouts), [checklist](https://developers.google.com/health/developer-checklist.md.txt), verified) | no |
| Health Connect (Android) | on-device only ([data types](https://developer.android.com/health-and-fitness/health-connect/data-types), verified) | no |
| Apple Health | on Apple devices only, no web API [unverified] | no |
| OnePlus/Oppo OHealth, Samsung Health, Huawei, Zepp/Xiaomi | no public write API, or partner approval only [unverified] | no |
| Polar, Suunto, Coros, Withings | read-only or partner programme only ([Polar AccessLink](https://www.polar.com/accesslink-api/), verified; others [unverified]) | partly |
| Strava | `POST /uploads` with FIT ([uploads](https://developers.strava.com/docs/uploads/), verified), but needs a client secret and reportedly a paid developer subscription since 2026 [unverified] | **yes** |
| [intervals.icu](https://forum.intervals.icu/t/api-access-to-intervals-icu/609) | **yes**, with a personal API key, no OAuth (verified) | yes |

**Conclusion (YAGNI):**
1. If wanted, the first step is a **local FIT export**: the user imports the file manually into Garmin Connect, Strava or intervals.icu. No network code, no tokens. Activity type e.g. FIT sport `training` / sub_sport `flexibility_training` or `generic` (values checked in Garmin's [FIT profile](https://github.com/garmin/fit-python-sdk/blob/main/garmin_fit_sdk/profile.py), verified). Summary values go into the description; platforms ignore custom fields [unverified].
2. Rust candidates: [rustyfit](https://crates.io/crates/rustyfit) (BSD-3-Clause, encode and decode, actively released) for writing; [fitparser](https://crates.io/crates/fitparser) as a test oracle. Check with `cargo deny`.
3. A direct upload (intervals.icu) only on real demand and only as an explicit user action. No platform where a shared client secret would have to ship in the binary.

**Privacy:** recordings may count as health data (GDPR Art. 9) [unverified]. Everything stays local by default; any export or upload is an explicit user action, and the values are labelled as personal trend values.
