import { useRef, useState } from 'react'
import { api } from '../api.js'
import { Badge, Card, Checks, PageHeader, Verdict } from '../ui.jsx'
import ProofView from './ProofView.jsx'

const clean = (s) => s.toLowerCase().replace(/[^0-9a-f]/g, '')

/** A valid file proves which key signed it, never who owns that key. */
function SignerCheck({ name, fingerprint }) {
  const [given, setGiven] = useState('')
  const g = clean(given)
  return (
    <Card title="Who signed it? You need to check this part">
      <div className="col">
        <p style={{ margin: 0 }}>The file calls itself <strong>{name || 'nothing'}</strong>, but anyone can make a file and write any name in it. What cannot be faked is the key it was signed with:</p>
        <div><span className="hash">{fingerprint}</span></div>
        <label className="f">Fingerprint the real issuer gave you <span className="hint">ask them directly, or use their own website, not this file</span>
          <input value={given} onChange={(e) => setGiven(e.target.value)} placeholder="ab12:cd34:…" spellCheck={false} />
        </label>
        {g && (g === clean(fingerprint)
          ? <Badge kind="ok">Same key: it was signed with the issuer's key</Badge>
          : <Badge kind="bad">Different key: do not treat this as coming from them</Badge>)}
      </div>
    </Card>
  )
}

export default function Verify() {
  const [text, setText] = useState('')
  const [res, setRes] = useState(null)
  const [err, setErr] = useState('')
  const [busy, setBusy] = useState(false)
  const file = useRef(null)

  const run = async (raw = text) => {
    setErr('')
    setRes(null)
    let json
    try { json = JSON.parse(raw) } catch { setErr('That is not valid JSON. Paste a proof bundle or evidence pack exactly as downloaded.'); return }
    setBusy(true)
    try {
      const r = await api.post('/v1/verify', json, { token: null })
      const bundle = r.kind === 'proof' ? (json.bundle && !json.format ? json.bundle : json) : null
      setRes({ ...r, bundle })
    } catch (e) { setErr(e.message) } finally { setBusy(false) }
  }

  const onFile = async (e) => {
    const f = e.target.files?.[0]
    if (!f) return
    const t = await f.text()
    setText(t)
    run(t)
  }

  return (
    <>
      <PageHeader title="Verify a proof" sub="Drop in a proof file to see whether it was changed after it was signed. No account needed, and nothing is stored." />
      <div className="col" style={{ gap: 16 }}>
        <Card>
          <div className="col">
            <textarea style={{ minHeight: 160, fontFamily: 'var(--mono)', fontSize: 12.5 }} value={text} onChange={(e) => setText(e.target.value)} placeholder='Paste a proof bundle or evidence pack (JSON)…' aria-label="Proof JSON" />
            <div className="row wrap">
              <button className="btn primary" disabled={busy || !text.trim()} onClick={() => run()}>{busy ? 'Verifying…' : 'Verify'}</button>
              <button className="btn" onClick={() => file.current?.click()}>Upload file…</button>
              <input ref={file} type="file" accept="application/json,.json" hidden onChange={onFile} />
              <span className="muted small">For maximum assurance, run the open-source verifier offline: <code>hsip-proof verify file.json</code></span>
            </div>
            {err && <div className="err">{err}</div>}
          </div>
        </Card>
        {res && res.kind === 'proof' && res.bundle && <ProofView bundle={res.bundle} verification={res.result} claimed signer={res.valid && <SignerCheck key={res.signer_fingerprint} name={res.org_name} fingerprint={res.signer_fingerprint} />} />}
        {res && res.kind === 'evidence_pack' && (
          <div className="col" style={{ gap: 16 }}>
            <Verdict valid={res.valid} kind="pack" />
            {res.valid && <SignerCheck key={res.signer_fingerprint} name={res.org_name} fingerprint={res.signer_fingerprint} />}
            <Card title={`${res.result.proof_count} records · ${res.result.anchored_count} anchored`}>
              <Checks checks={res.result.checks} />
              {res.result.invalid_proofs.length > 0 && <div className="err" style={{ marginTop: 12 }}>Failed records: {res.result.invalid_proofs.join(', ')}</div>}
            </Card>
          </div>
        )}
      </div>
    </>
  )
}
