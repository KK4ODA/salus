// Writes the invented records. See README.md.
import { createRequire } from "node:module";
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
const { chromium } = createRequire(import.meta.url)("playwright");

const out = (name) => fileURLToPath(new URL(name.includes("/") ? name : `synthetic/${name}`, import.meta.url));
const style = `body{font:11pt/1.5 "Liberation Sans",Arial,sans-serif;color:#1c2428;margin:0}
h1{font-size:17pt;margin:14pt 0 6pt}h2{font-size:12pt;margin:14pt 0 4pt}p{margin:0 0 7pt}
.org{display:flex;justify-content:space-between;border-bottom:1.5pt solid #44606b;padding-bottom:6pt;font-size:9.5pt;color:#44606b}
.org b{font-size:12pt}table{width:100%;border-collapse:collapse;margin:6pt 0}td,th{text-align:left;padding:4pt 6pt 4pt 0;border-bottom:.5pt solid #b9c4c8}
.id{margin:8pt 0;font-size:10pt}.new{break-before:page}`;
const id = `<p class="id">Patient: Robin Vale<br>Date of birth: 04/02/1971<br>Record number: 000-EXAMPLE</p>`;
const org = (name, place) => `<div class="org"><b>${name}</b><span>${place}</span></div>`;
const heart = org("Northgate Heart Institute", "200 Example Way, Suite 4");
const lake = org("Lakeside Family Medicine", "15 Sample Street");
const lab = org("Northgate Laboratories", "210 Example Way");
const rows = (head, all) =>
  `<table><tr>${head.map((h) => `<th>${h}</th>`).join("")}</tr>${all.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</table>`;
const result = ["Test", "Result", "Unit", "Reference interval"];
const echo = `<h1>Echocardiogram report</h1>${id}<p>Study date: 05/28/2026</p><p>Ordered by: Daniel Osei, MD</p>
<h2>Technique</h2><p>Transthoracic study with Doppler. Image quality was good.</p>
<h2>Findings</h2><p>Left ventricular size and wall thickness are normal. Ejection fraction is estimated at 60 percent. The mitral valve shows trace regurgitation. No pericardial effusion.</p>
<h2>Impression</h2><p>Normal echocardiogram.</p>`;

const pdfs = {
  "AVS_download.pdf": `${heart}<h1>AFTER-VISIT SUMMARY</h1>${id}
<p>Date of visit: 11/19/2026<br>Seen by: Daniel Osei, MD, Cardiology<br>PCP: Helen Abara, MD</p>
<h2>What we discussed</h2><p>Blood pressure in the office was 124/78. The echocardiogram from May was normal. You mentioned light-headedness on standing in October, which has not returned.</p>
<h2>Medication changes</h2><p>Increase atorvastatin from 10 mg to 20 mg daily. Continue lisinopril 10 mg daily.</p>
<h2>Tests ordered</h2><p>Repeat lipid panel in 3 weeks.</p>
<div class="new">${heart}<h2>Your next steps</h2><p>Return in 6 months. Next appointment: 05/20/2027.</p><p>Call the office if light-headedness returns.</p><p>A copy of this summary was not sent to other offices.</p></div>`,
  "lipid-panel.pdf": `${lab}<h1>Laboratory report: lipid panel</h1>${id}
<p>Collected: 12/09/2026 07:52<br>Reported: 12/10/2026<br>Ordering provider: Daniel Osei, MD<br>Specimen: Serum</p>
${rows(result, [["Cholesterol, total", "161", "mg/dL", "below 200"], ["LDL cholesterol, calculated", "88", "mg/dL", "below 100"], ["HDL cholesterol", "52", "mg/dL", "above 40"], ["Triglycerides", "105", "mg/dL", "below 150"], ["hs-CRP", "&lt;0.3", "mg/L", "below 3.0"]])}`,
  "annual-blood-work.pdf": `${org("Lakeside Clinical Lab", "17 Sample Street")}<h1>Laboratory results</h1>${id}
<p>Date collected: Nov 20, 2025<br>Provider: Helen Abara, MD</p>
${rows(result, [["Hemoglobin A1c", "5.7", "%", "4.0 to 5.6"], ["Creatinine", "1.00", "mg/dL", "0.70 to 1.30"], ["Potassium", "4.2", "mmol/L", "3.5 to 5.1"], ["TSH", "2.8", "mIU/L", "0.4 to 4.5"], ["LDL cholesterol, calculated", "131", "mg/dL", "below 100"]])}`,
  "echo_report.pdf": heart + echo,
  "echo_from_portal.pdf": `<style>body{font-size:12.5pt}</style>${heart}${echo}`,
  "derm visit.pdf": `${org("Lindqvist Dermatology", "8 Placeholder Road")}<h1>Office visit</h1>${id}
<p>Date of service: 12/02/2026<br>Clinician: Tomas Lindqvist, MD</p>
<h2>Chief complaint</h2><p>Changing spot on the left forearm.</p><h2>Assessment and plan</h2>
<p>Irregular 5 mm lesion. Shave biopsy taken today. The pathology report is expected within 10 days.</p>`,
  "medication-list-lakeside.pdf": `${lake}<h1>Current medications</h1>${id}<p>Date: 10/12/2026<br>Helen Abara, MD</p>
${rows(["Medication", "Dose", "How often"], [["Lisinopril", "10 mg", "daily"], ["Atorvastatin", "10 mg", "daily"], ["Vitamin D3", "1000 IU", "daily"]])}`,
  "Northgate medications.pdf": `${heart}<h1>Medication list</h1>${id}<p>Date: 11/19/2026<br>Daniel Osei, MD</p>
${rows(["Medication", "Dose", "How often"], [["Lisinopril", "20 mg", "daily"], ["Atorvastatin", "20 mg", "daily"]])}`,
  "referral.pdf": `${lake}<h1>Referral</h1>${id}<p>Date: 06/15/2026</p><p>Referred to: Priya Raman, MD, Endocrinology</p>
<p>Referring provider: Helen Abara, MD</p><h2>Reason for referral</h2><p>Slowly rising hemoglobin A1c since 2024. Please advise.</p>`,
  "immunizations.pdf": `${lake}<h1>Immunization record</h1>${id}<p>Printed 10/02/2024</p>
${rows(["Vaccine", "Given on", "Lot number"], [["Influenza", "10/02/2024", "EX-1001"], ["COVID-19", "10/02/2024", "EX-1002"], ["Tetanus, diphtheria, pertussis", "08/14/2019", "EX-0420"]])}`,
  "colonoscopy.pdf": `${org("Example Endoscopy Center", "90 Specimen Avenue")}<h1>Procedure report: colonoscopy</h1>${id}
<p>Date of procedure: March 8, 2022</p><p>Sedation: moderate</p><h2>Findings</h2><p>One 4 mm polyp removed from the sigmoid colon. The rest of the examination was normal.</p><p>Repeat in 7 years.</p>`,
  "eob_january.pdf": `${org("Example Health Plan", "PO Box 000")}<h1>Explanation of benefits</h1><p>Member: Robin Vale</p><p>Service date: 01/14/2026</p>
<p>Claim number: 0000-EXAMPLE</p>${rows(["Service", "Billed", "Plan paid", "You may owe"], [["Office visit", "$210.00", "$165.00", "$45.00"]])}<p>This is not a bill.</p>`,
  "scan0001.pdf": `${org("Lakeside Family Medicine", "")}<p>Robin Vale was seen on 03/04/2025 and again on 05/06/2025. Both visits were routine and no treatment was needed.</p>`,
  "later/biopsy.pdf": `${lab}<h1>Surgical pathology report</h1>${id}
<p>Collected: 12/02/2026<br>Reported: 12/10/2026<br>Ordering provider: Tomas Lindqvist, MD</p>
<h2>Specimen</h2><p>Skin, left forearm, shave biopsy.</p><h2>Final diagnosis</h2><p>Benign melanocytic nevus. Margins are clear.</p>`,
};

const texts = {
  "portal message.txt": `Portal message
From: Helen Abara, MD
Sent: 12/11/2026
To: Robin Vale

Hello Robin,

Thank you for telling me about the visit with cardiology. Please send me the new cholesterol result when you have it.

Helen Abara
Lakeside Family Medicine
`,
  "ccd.xml": `<?xml version="1.0" encoding="UTF-8"?>
<ClinicalDocument xmlns="urn:hl7-org:v3">
  <title>Clinical summary</title>
  <component><section><title>Allergies</title><text><list><item>Penicillin: rash, reported 1998</item></list></text></section></component>
  <component><section><title>Problems</title><text><paragraph>Essential hypertension</paragraph><paragraph>Hyperlipidemia</paragraph></text></section></component>
</ClinicalDocument>
`,
  "My doctors.md": `---
tags: [health]
---
# My doctors

## Primary care

### Dr. Helen Abara
- **Practice:** Lakeside Family Medicine
- **Phone:** 555-555-0110
- **Fax:** 555-555-0111
- **Address:** 15 Sample Street
- **Portal:** [FollowMyHealth](https://portal.lakeside.example)
- Likes a short summary after every specialist visit

## Specialists

| Doctor | Specialty | Practice | Phone |
|---|---|---|---|
| Dr. Daniel Osei | Cardiology | Northgate Heart Institute | 555-555-0142 |
| Dr. Priya Raman | Endocrinology | Northgate Endocrinology | 555-555-0150 |

## Dermatology

### Tomas Lindqvist, MD
8 Placeholder Road
Tel 555-555-0160, office@lindqvist.example

## Eye clinic
Phone: 555-555-0170

## Ideas
- Ask about a home blood pressure cuff
`,
};

texts["later/appointments.ics"] = `BEGIN:VCALENDAR
VERSION:2.0
PRODID:-//Invented//Calendar//EN
BEGIN:VEVENT
UID:osei-may@calendar.example
DTSTART;TZID=America/New_York:20270520T094000
SUMMARY:Cardiology\\, Dr. Osei
LOCATION:Northgate Heart Institute\\, 200 Example Way
END:VEVENT
BEGIN:VEVENT
UID:raman@calendar.example
DTSTART:20261214T150000Z
SUMMARY:Priya Raman follow-up
END:VEVENT
BEGIN:VEVENT
UID:raman-old@calendar.example
STATUS:CANCELLED
DTSTART;VALUE=DATE:20261201
SUMMARY:Priya Raman
END:VEVENT
BEGIN:VEVENT
UID:dinner@calendar.example
DTSTART;TZID=America/New_York:20261216T190000
SUMMARY:Dinner with Sam
END:VEVENT
END:VCALENDAR
`.replaceAll("\n", "\r\n");

const letter = `<style>body{font:20px/1.7 "Liberation Serif",serif;padding:70px 80px;background:#efece3;color:#26231d;width:760px;transform:rotate(-.7deg)}</style>
<b>Northgate Heart Institute</b><p>14 August 2025</p><p>To whom it may concern,</p><p>Robin Vale was seen in our clinic today for palpitations. The recording over 24 hours showed no abnormal rhythm.</p><p>No follow-up is needed unless the symptoms return.</p><p>Daniel Osei, MD</p>`;

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 920, height: 1150 } });
for (const [name, body] of Object.entries(pdfs)) {
  await page.setContent(`<!doctype html><title>Invented record</title><style>${style}</style>${body}`);
  await page.pdf({ path: out(name), format: "Letter", margin: { top: "18mm", bottom: "18mm", left: "20mm", right: "20mm" } });
}
await page.setContent(`<!doctype html><body>${letter}`);
await page.screenshot({ path: out("IMG_2025.jpg"), type: "jpeg", quality: 72 });
await browser.close();
for (const [name, text] of Object.entries(texts)) writeFileSync(out(name), text);
