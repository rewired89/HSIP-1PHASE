# Pain evidence for HSIP (checked 2026-12-01)

Tags: **verified** = text read at a page that reproduces the rule; **secondary** = law firm, vendor or news summary; **unverified** = claimed somewhere, not checked. Nothing here is legal advice. Check every date against the official source before you quote it to a customer.

## What the evidence says in one paragraph

Real, checkable rules say regulated users of automated systems must keep records. But I found **no enforcement action or court order where the missing piece was a tamper-evident decision log**. The deadlines are slipping, not arriving. The strongest "buyers are asking" evidence comes from vendors who sell compliance tools, so treat it as a hint, not proof. Only interviews can settle this.

## Rules and deadlines

| # | Item | Tag | What it says | Source |
|---|---|---|---|---|
| E1 | EU AI Act Art. 12, 19, 26(6) | verified (reproduction of the text; confirm on EUR-Lex) | High-risk systems "shall technically allow for the automatic recording of events (logs)". Providers (Art. 19) and deployers (Art. 26(6)) keep the logs "at least six months", unless other law says otherwise. Banks and insurers keep them as part of their financial documentation. | https://artificialintelligenceact.eu/article/12/ , /article/19/ , /article/26/ |
| E2 | Deadline moved | secondary, provisional | A provisional deal on 7 May 2026 would move standalone high-risk obligations from 2 Aug 2026 to **2 Dec 2027**, and product-embedded ones to 2 Aug 2028. The page says it still needs formal adoption and publication. I could not confirm that happened. | https://cms.law/en/gbr/publication/The-EU-s-Digital-Omnibus-on-AI-What-the-Provisional-Agreement-Really-Changes |
| E3 | Court rules on electronic records, FRE 902(13) and 902(14) | secondary | A qualified person can certify that the hash of the original data and the copy match, instead of live testimony (in force since 1 Dec 2017). The certifier is a human; a platform does not replace them. | https://www.govinfo.gov/content/pkg/USCODE-2023-title28/html/USCODE-2023-title28-app-federalru-dup2-rule902.htm and https://www.fjc.gov/sites/default/files/materials/35/Evidence Rules 902 13 and 14 Video Transcript.pdf |
| E4 | NAIC Model Bulletin on AI at insurers | secondary | Adopted Dec 2023. Applies only where a state adopts it. Regulators can ask for documentation, including on third-party AI. Exact retention wording **unverified**. | https://content.naic.org/sites/default/files/2023-12-4%252520Model%252520Bulletin_Adopted_0.pdf (not read in full) |
| E5 | HIPAA audit controls, 45 CFR 164.312(b) | secondary | "Required", no optional version. Covered entities and vendors must record and review activity in systems with patient data. The "six years" retention figure some guides give is **unverified**. | https://www.parloa.com/knowledge-hub/hipaa-audit-trail-requirements/ (vendor guide) |
| E6 | Bank model risk guidance | secondary | The 2011 SR 11-7 was replaced on 17 Apr 2026 (Fed SR 26-2, OCC Bulletin 2026-13). Reports say it **excludes generative and agentic AI**. A request for information on AI is expected. This weakens the bank wedge for now. | https://www.occ.gov/news-issuances/bulletins/2026/bulletin-2026-13.html (not read) and https://kpmg.com/us/en/articles/2026/model-risk-management-revised-interagency-guidance-reg-alert.html |
| E7 | Colorado AI Act | secondary, stale | Delayed to 30 Jun 2026 (2025 sources). I found nothing from 2026, so the current status is **unverified**. | https://www.akingump.com/en/insights/ai-law-and-regulation-tracker/colorado-postpones-implementation-of-colorado-ai-act-sb-24-205 |

## Real cases

| # | Item | Tag | Note | Source |
|---|---|---|---|---|
| E8 | Lawyers fined for fake AI citations (US fines of $1,000 to $5,000 reported, Oct 2025) | secondary | The problem was hallucinated citations, **not** missing logs. Weak evidence for our pain. | https://news.bloomberglaw.com/antitrust/fake-ai-citations-produce-fines-for-california-alabama-lawyers |

## Buyers asking

| # | Item | Tag | Note | Source |
|---|---|---|---|---|
| E9 | Enterprise AI vendor questionnaires asking for audit trails | secondary, vendor marketing | Drata says security teams are adding AI-agent sections; TechTarget lists "complete, immutable, tamper-evident" logs as a checkpoint. All sellers of compliance tools. Statistics unverified. | https://drata.com/blog/dimensions-of-trust , https://www.techtarget.com/enterprise-software/feature/AI-agents-in-enterprise-software-Questions-to-ask-vendors |
| E10 | Law-firm outside counsel guidelines asking for records of AI tool use | secondary, vendor marketing | Intapp says some financial, healthcare and government clients require pre-approval and records. Another source says nearly 60% of law departments have no formal guidelines. | https://www.intapp.com/blog/law-firm-ai-governance-ocg-compliance/ |
| E11 | AIUC-1 agent certification plus insurance | secondary | Certified so far per press: Harvey, Intercom Fin, UiPath, ElevenLabs, Sierra and others. **No source confirmed it requires tamper-evident logs.** The "insurers require it" claim is **unverified**. | https://www.harvey.ai/blog/the-first-certified-ai-agents-in-legal-harvey-achieves-aiuc-1 |

## Demand signals and prior art (this is the most useful part)

| # | Item | Tag | Note | Source |
|---|---|---|---|---|
| E12 | A user asking for hash-chained agent logs | verified (title and summary read in search) | NousResearch hermes-agent issue 487 asks for an action-level log with hash chaining. LiteLLM discussion 34638 proposes a lifecycle audit event. These are the only real "someone asked" signals I found. | https://github.com/NousResearch/hermes-agent/issues/487 , https://github.com/BerriAI/litellm/discussions/34638 |
| E13 | Free open source already does this | verified (README read in full) | halo-record: Apache-2.0, hash-chained agent records, 86 stars, offline HTML verifier, optional witness and RFC 3161 timestamps. Its own limits: a witness you run yourself "commits history to you", and nothing proves every real action passed through the recorder. | https://github.com/bkuan001/halo-record |
| E14 | Many similar projects and posts | secondary | At least 6 posts and projects (DEV, HackerNoon, LangChain forum, aileron, GuardClaw). The idea is **not novel** and the field is crowded. | search results, see `kill-test.md` |

## Not found (say so out loud)

- No enforcement action or court order where a missing tamper-evident decision log was the violation.
- No Langfuse or OpenTelemetry GitHub issue asking for tamper-evident logs (I did not search those repos directly; do that before outreach to them).
- No source that says AIUC-1 or insurers require tamper-evident logs.
