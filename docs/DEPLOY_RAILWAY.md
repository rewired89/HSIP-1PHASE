# Put HSIP live on Railway

About 15 minutes in the Railway website. Nothing to install. The image was built and started in testing on 2026-12-27 (port set by the host, disk owned by root, sign-up and every console page checked).

> **Already live? Never set a new `HSP_MASTER_KEY`.** The first start without it creates `/data/master.key`, and everything is encrypted with that key. A different value stops the server from starting. Instead, back up the existing one: in Railway, right-click the service, **Copy SSH Command**, paste it in PowerShell (needs the Railway CLI, `brew install railway`), run `cat /data/master.key`, and save the 64 characters in your password manager. You may then set `HSP_MASTER_KEY` to that exact value.

## 1. Make two secret keys (PowerShell 7)

Run this twice. The first result is `HSP_MASTER_KEY`, the second is `HSP_OPERATOR_KEY`.

```powershell
-join ([System.Security.Cryptography.RandomNumberGenerator]::GetBytes(32) | ForEach-Object { $_.ToString('x2') })
```

Save both in your password manager **before** going on. If the master key is lost, every organization's signing key is lost with it, and no proof can be signed again under those keys.

## 2. Create the service

1. railway.com, **New Project**, **Deploy from GitHub repo**, pick `HSIP-1PHASE`, branch `main`. Railway reads `railway.toml` and builds `Dockerfile.platform` by itself.
2. In the service, **Settings**, **Networking**, **Generate Domain**. Copy the address (looks like `something.up.railway.app`).
3. Right-click the service, **Attach Volume**, mount path `/data`. Without it, all accounts and proofs vanish on every redeploy.

## 3. Variables (service, Variables tab)

| Name | Value |
|---|---|
| `HSP_MASTER_KEY` | first key from step 1 |
| `HSP_OPERATOR_KEY` | second key from step 1 (opens the Admin login at `/operator`) |
| `HSP_PUBLIC_URL` | `https://` plus the domain from step 2 |
| `HSP_CLIENT_IP_HEADER` | `x-real-ip` |
| `HSP_OTS` | `1` (free Bitcoin timestamps through OpenTimestamps) |

Do not set `PORT`; Railway sets it. Leave the Stripe and email variables out for now: with them unset, upgrades are applied by you from the Admin login and invitations are copy-paste links.

## 4. Check it

Open `https://<your domain>/health` (should say ok), then the domain itself, sign up, create a stream and an API key, and send one test record from the Quickstart page.

## What this costs and what it does not do

- Railway bills for running time and disk. One small service with a 1 GB volume is the smallest setup; check the Usage page after a few days.
- One machine, SQLite on the volume. Back up the volume (Railway volume backups) and keep the master key outside Railway too.
- `x-real-ip` is the header Railway's public edge sets for the visitor's address. Railway's own forum says this is not a written guarantee, so per-IP limits are best effort.
- Plans and prices come from `crates/hsip-platform/src/plans.rs` (Starter is free: 1,000 proofs a month, 2 streams, 2 seats). The paid prices there (Team $79, Business $399 a month) are confirmed by the owner; payment is off until Stripe is configured.
