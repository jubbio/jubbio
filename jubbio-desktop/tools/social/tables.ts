import { request } from './bridge'
export { appsAPI } from '../../../src/api/apps'

// Only the short-lived game ticket authorizes table cleanup, never the account credential.
export async function scopedAppRequest<T>(path: string, ticket: string, params: unknown,
  method = 'POST', signal?: AbortSignal): Promise<T> {
  const { data } = await request(method, '/api/v1/apps/' + path, params, { signal, ticket })
  return data.data as T
}
