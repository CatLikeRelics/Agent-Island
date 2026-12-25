export function adjacentPageId<T extends string>(ids: readonly T[], current: T, direction: -1 | 1): T | undefined {
  if (!ids.length) return undefined
  const index = ids.indexOf(current)
  if (index < 0) return ids[0]
  return ids[(index + direction + ids.length) % ids.length]
}
