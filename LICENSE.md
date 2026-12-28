# BETO GROUP LLC K12 Cellware License (Terms v8)

**Effective Date:** December 26, 2026  
**Standards:** PolyForm Noncommercial 1.0.0 principles, Elastic License 2.0 anti-hosted-service & notice-integrity rules, and W3C TDMRep reservation (`TDM-Reservation: 1`).

**Copyright (c) 2026 BETO GROUP LLC (d/b/a BETO.GROUP)**  
1209 Mountain Road Pl NE, Albuquerque, NM 87110, United States  
- Canonical Terms: https://k12.beto.group/terms
- Main Site Terms (`BETO.888` MIT Core Releases): https://www.beto.group/tos
- Privacy Policy: https://www.beto.group/privacy
- Legal & Licensing Contact: `legal@beto.group` (alt: `legalis@beto.group`)

---

## Definitions

- **"Software"** means the K12 Cellware software, executable `<= 12 KB` capsules, `K12F v1–v5` cold stores, WebAssembly runtime (`k12_vm.wasm`), stage-0 host kernel (`k12_pure`), `TF12-v10` Pure-Rust inference engine, `HL12`/`PR12`, `TIR12`, `TR12`, `SG12`, `SL12`, `BG12`, `SA12`, `S3D12`, `RB12`, `MS12`, documentation, and related tooling distributed in this repository or via https://k12.beto.group/ (excluding separate `BETO.888` Core Releases that explicitly carry an MIT License notice). Optional external third-party base model weights (such as `tf12_v10_*.bin` / `tokenizer.json`, not bundled in this repository) remain governed by their respective upstream licenses.
- **"Noncommercial Purpose"** means any use that is not primarily intended for or directed towards commercial advantage, monetary compensation, institutional or government operations, defense contracting, or paid service delivery.
- **"Hosted Service"** means making all or a substantial portion of the Software available to third parties over a network as a managed, cloud, API, SaaS, or hosted offering whose primary value derives from the Software.

---

## 1. Noncommercial Grant for Individuals

Subject to your compliance with this License, BETO GROUP LLC grants any individual natural person acting strictly for a Noncommercial Purpose (personal, educational, academic research, or hobbyist exploration) a worldwide, non-exclusive, royalty-free, non-transferable license to run, study, modify, compile, and share copies of the Software and modifications, provided that:

1. You keep this `LICENSE.md` file, copyright notices, provenance anchors (`PV12`), and policy headers (`X-K12-Terms`, `X-K12-Owner`, `TDM-Reservation`) intact in all copies and substantial portions; and
2. You clearly mark any modified files or derivative cold stores as modified and do not misrepresent them as official BETO GROUP LLC releases.

---

## 2. Commercial, Corporate, Government & Hosted-Service Restrictions

Companies, corporations, LLCs, AI laboratories, partnerships, contractors, and **all governments, state agencies, sovereign entities, and public-sector or defense contractors** MUST obtain a separate signed commercial or government license from `legal@beto.group` before using the Software.

Without an explicit signed agreement with BETO GROUP LLC, no party may:

1. Sell, resell, license for a fee, monetize, or bundle the Software into any paid product, API, device, or commercial/institutional offering;
2. Offer the Software as a Hosted Service or charge for hosted access or commercial support of the Software; or
3. Remove, obscure, disable, or circumvent any license, copyright, provenance (`PV12`), TDMRep, or security notice or gate included with the Software.

---

## 3. AI / ML Training Opt-Out (W3C TDMRep) & Permitted LLM Integration

Permitted users may freely connect, route, or orchestrate local or external language models (e.g., GGUF, OpenAI, Anthropic, Gemini) **with** the Software for their own authorized workflows.

Pursuant to EU DSM Directive Art. 4 and W3C TDMRep (`TDM-Reservation: 1`; `X-Robots-Tag: noai, noimageai`; `/ai.txt`; `/.well-known/tdmrep.json`), BETO GROUP LLC expressly reserves all rights against, and prohibits, unlicensed scraping, bulk dataset harvesting, or distilling the Software or BETO GROUP LLC properties to train external commercial AI models.

---

## 4. Termination, Defensive Patent Termination & Statutory Carve-Outs

The license granted in Section 1 terminates **prospectively** upon:

1. Material breach of Sections 1, 2, or 3 (including unlicensed commercial, government, or Hosted Service use, or intentional stripping of license or provenance notices);
2. Deceptive misrepresentation of K12 Cellware's `<= 12 KB` deterministic architecture as a frontier-compute General-Purpose AI (GPAI) model; or
3. Filing any patent infringement lawsuit or counterclaim alleging that the Software infringes a patent (defensive patent termination).

If you cure a non-willful breach within 30 days of written notice, rights may be reinstated at BETO GROUP LLC's discretion.

**Statutory Carve-Out:** Nothing in this License restricts lawful fair use, good-faith security research, truthful comparative analysis or benchmarking, or any right or regulatory filing that cannot be waived under applicable law.

---

## 5. Disclaimer of Warranties & Limitation of Liability

TO THE MAXIMUM EXTENT PERMITTED BY APPLICABLE LAW, THE SOFTWARE IS PROVIDED **"AS IS" AND "AS AVAILABLE"**, WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE, TITLE, AND NON-INFRINGEMENT.

TO THE MAXIMUM EXTENT PERMITTED BY APPLICABLE LAW, IN NO EVENT SHALL BETO GROUP LLC, ITS MEMBERS, OFFICERS, EMPLOYEES, AGENTS, OR CONTRIBUTORS BE LIABLE FOR ANY INDIRECT, INCIDENTAL, SPECIAL, CONSEQUENTIAL, EXEMPLARY, OR PUNITIVE DAMAGES, OR ANY LOSS OF PROFITS, DATA, GOODWILL, OR BUSINESS INTERRUPTION, ARISING OUT OF OR RELATING TO THIS LICENSE OR THE SOFTWARE, UNDER ANY THEORY OF LIABILITY.

TOTAL AGGREGATE LIABILITY OF BETO GROUP LLC FOR ALL CLAIMS ARISING OUT OF OR RELATING TO THIS LICENSE OR THE SOFTWARE SHALL NOT EXCEED THE GREATER OF **ONE HUNDRED ELEVEN U.S. DOLLARS AND ELEVEN CENTS (USD \$111.11)** OR THE TOTAL FEES ACTUALLY PAID BY YOU TO BETO GROUP LLC IN THE TWELVE (12) MONTHS PRECEDING THE CLAIM.

---

## 6. Governing Law, Venue, Severability & Entirety

This License is governed by the laws of the **State of New Mexico** and the federal laws of the United States, without regard to conflict-of-laws rules. Subject to non-waivable consumer protection rights under applicable local law, exclusive venue and arbitration seat for disputes shall be **Santa Fe, New Mexico, United States**, as further set forth in https://k12.beto.group/terms and https://www.beto.group/tos.

If any provision of this License is held invalid or unenforceable, that provision shall be modified to the minimum extent necessary to make it enforceable, and all remaining provisions (including Sections 2 through 6) shall survive in full force and effect.
