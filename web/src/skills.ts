import { companyCall, CompanyError } from './companies.ts'
import { employeePath } from './employeeKeys.ts'
import type { Employee } from './employeeKeys.ts'
import { validServiceAccountSubject as uuid } from './permissions.ts'

type Reference = { guid: string; name: string; version: string; skillHash: string }
type Pin = Reference & { integrity: string; dependsOn: string[]; isDeprecated: boolean }
type Endpoint = { serviceId: string; endpointId: string }
export type Manifest = {
  items: (Reference & { ref: string; depth: number })[]
  packages: Pin[]
  requiredServices: Endpoint[]
}
export type Comparison = Pick<Employee, 'issuer' | 'subject' | 'organizationId' | 'workspaceId' | 'agentId'> &
  Omit<Manifest, 'items'> & { requestId: string; profileVersion: number; activated: false; blockers: string[] }

const limit = 2 * 1024 * 1024
const unknown = ['catalog', 'license', 'withdrawal', 'compatibility', 'permission', 'trial']
function invalid(): never { throw new CompanyError(422, 'invalid_skill_check') }
function tooLarge(): never { throw new CompanyError(413, 'skill_too_large') }
function checkKeys(value: object, keys: string[]) {
  if (!value || typeof value !== 'object' || Object.keys(value).some(k => !keys.includes(k))) invalid()
}
export function readManifest(raw: string): Manifest {
  if (raw.length > limit) tooLarge()
  let m: Manifest
  try { m = JSON.parse(raw) } catch { return invalid() }
  checkKeys(m, ['packages', 'items', 'requiredServices'])
  if (!Array.isArray(m.items) || !Array.isArray(m.packages) || m.packages.length !== m.items.length + 1 ||
      m.items.length > 500 || !Array.isArray(m.requiredServices)) invalid()
  for (const p of m.packages) {
    checkKeys(p, ['guid', 'name', 'version', 'skillHash', 'integrity', 'dependsOn', 'isDeprecated'])
    if (!uuid(p.guid) || typeof p.name !== 'string' || !/^[a-z0-9][a-z0-9-]{0,63}$/.test(p.name) ||
        typeof p.version !== 'string' || !/^(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(p.version) ||
        typeof p.skillHash !== 'string' || !/^[a-f0-9]{64}$/.test(p.skillHash) || typeof p.integrity !== 'string' ||
        !/^sha256-[a-zA-Z0-9+/]{43}=$/.test(p.integrity) || typeof p.isDeprecated !== 'boolean' ||
        !Array.isArray(p.dependsOn) || p.dependsOn.some(x => typeof x !== 'string')) invalid()
  }
  for (const [i, item] of m.items.entries()) {
    checkKeys(item, ['ref', 'name', 'guid', 'version', 'skillHash', 'depth'])
    const p = m.packages[i]
    if (p.guid !== item.guid || item.ref !== p.name + '@' + p.version || item.name !== p.name || item.version !== p.version ||
        p.skillHash !== item.skillHash || !Number.isSafeInteger(item.depth) || item.depth < 0) invalid()
  }
  for (const s of m.requiredServices) {
    checkKeys(s, ['serviceId', 'endpointId'])
    if (!uuid(s.serviceId) || !uuid(s.endpointId)) invalid()
  }
  return m
}

async function encode(file: File) {
  const bytes = new Uint8Array(await file.arrayBuffer())
  let binary = ''
  for (let i = 0; i < bytes.length; i += 8192) binary += String.fromCharCode(...bytes.subarray(i, i + 8192))
  return btoa(binary)
}

function samePin(p: Pin, want: Pin) {
  return p?.guid === want.guid && p.version === want.version && p.name === want.name && p.skillHash === want.skillHash &&
    p.integrity === want.integrity && p.isDeprecated === want.isDeprecated && JSON.stringify(p.dependsOn) === JSON.stringify(want.dependsOn)
}

export async function checkSkill(e: Employee, profileVersion: number, manifest: Manifest, files: File[],
  signal: AbortSignal, request = fetch): Promise<Comparison> {
  signal.throwIfAborted()
  const { issuer, subject } = e
  const path = employeePath(e) + '/skills/check'
  if (!Number.isSafeInteger(profileVersion) || profileVersion < 1 || files.length !== manifest.packages.length ||
      files.some(f => !f?.size)) invalid()
  if (files.reduce((n, f) => n + 4 * Math.ceil(f.size / 3), 0) > limit) tooLarge()
  const requestId = crypto.randomUUID()
  const packages = await Promise.all(manifest.packages.map(async (p, i) => ({ ...p, packageBase64: await encode(files[i]) })))
  const body = { issuer, subject, requestId, profileVersion, items: manifest.items, packages, requiredServices: manifest.requiredServices }
  if (new TextEncoder().encode(JSON.stringify(body)).length > limit) tooLarge()
  const v: Comparison = await companyCall(path, subject, signal, request, body, 'POST')
  if (v?.issuer !== issuer || v.subject !== subject || v.organizationId !== e.organizationId || v.workspaceId !== e.workspaceId ||
      v.agentId !== e.agentId || v.profileVersion !== profileVersion || v.requestId !== requestId || v.activated !== false ||
      !Array.isArray(v.packages) || v.packages.length !== packages.length || !v.packages.every((p, i) => samePin(p, packages[i])) ||
      !Array.isArray(v.requiredServices) || v.requiredServices.length !== manifest.requiredServices.length ||
      !v.requiredServices.every((s, i) => s?.serviceId === manifest.requiredServices[i].serviceId && s.endpointId === manifest.requiredServices[i].endpointId) ||
      !Array.isArray(v.blockers) || !unknown.every(b => v.blockers.includes(b))) throw new CompanyError(503, 'skill_unconfirmed')
  return v
}
