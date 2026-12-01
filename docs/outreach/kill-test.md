# Kill test: what would prove us wrong

Write the verdict after each batch of conversations. Do not move the goalposts afterwards.

## Three beliefs

**B1. Companies that sell AI agents to regulated buyers are being asked, in writing, for tamper-evident records.**
Today's evidence: vendor marketing only (E9, E10). One real GitHub request (E12).
Dead if: of the first 5 conversations, fewer than 2 have received a written request like this, or none lost or delayed a deal over it.

**B2. Free tools and what they already have are not enough.**
Today's evidence: against us. halo-record is free, Apache-2.0, has an offline verifier, witness and RFC 3161 (E13).
Dead if: 3 or more prospects say they would use a free recorder, their cloud logs or write-once storage (for example cloud object lock, from general knowledge, not checked here), or that their auditor already accepts plain logs.

**B3. Someone who is not the operator holding the checkpoints (a third-party witness) matters to a buyer.**
Today's evidence: halo-record's own README admits a witness you run yourself "commits history to you", and a chain alone cannot catch a rewritten history. That is our gap to fill, but nobody has told us they care.
Dead if: prospects say "our own logs are fine, nobody ever asks who holds them", or their security team asks for a SOC 2 report or a pen test (we have neither, `CLAUDE.md` Known gaps) before they would even try a pilot.

## Strongest case that nobody will pay

1. Deadlines are moving away: EU high-risk obligations proposed for Dec 2027 (E2), the new US bank guidance leaves out agentic AI (E6), Colorado status unknown (E7).
2. Courts and regulators so far punish wrong outputs, not missing logs (E8).
3. The idea is common and free versions exist (E12, E13, E14).
4. We have no customers, no hosted service and no independent audit.
5. The court-records angle (E3) is done by a human certifier with forensic tools, not by a platform.

## Existing tools to name in every conversation

immudb, Sigstore Rekor, Guardtime KSI, Certificate Transparency (all from `CLAUDE.md`), and halo-record (E13). Ask what they use today.

## Pass mark for the first 5 conversations

B1 true in at least 2, B2 not killed in at least 3, and at least 1 person agrees in writing to an intro or a pilot scope. Otherwise stop outreach and rethink the buyer, do not write more code.
