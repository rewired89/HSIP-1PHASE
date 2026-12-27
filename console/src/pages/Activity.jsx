import { useOrg } from '../auth.jsx'
import { Empty, Gate, PageHeader, useLoad } from '../ui.jsx'
import { RecordsTable } from './Records.jsx'

export default function Activity() {
  const org = useOrg()
  const st = useLoad(() => org.get('/streams'), [org.id])
  return (
    <>
      <PageHeader title="Audit trail" sub="What happened in your account: sign-ins, new keys, team changes and exports. These are signed records too." />
      <Gate state={st}>
        {(d) => {
          const sys = d.streams.find((s) => s.kind === 'system')
          return sys ? <RecordsTable streamId={sys.id} /> : <Empty title="No audit stream" />
        }}
      </Gate>
    </>
  )
}
