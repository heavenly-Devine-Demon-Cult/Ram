export interface VersionInfo {
  id: string;
  label: string;
  status: 'current' | 'future';
  docsPath: string;
}

/**
 * Documentation version registry. Only the current release has docs today;
 * the shape lets future versions mount under /documentation/vX.Y/ without
 * changing the search, sidebar or layout components.
 */
export const CURRENT_VERSION = '0.24.0';

export const VERSIONS: VersionInfo[] = [
  {
    id: CURRENT_VERSION,
    label: `v${CURRENT_VERSION}`,
    status: 'current',
    docsPath: '/documentation',
  },
];

export function getCurrentVersion(): VersionInfo {
  return VERSIONS.find((v) => v.status === 'current') ?? VERSIONS[0];
}

export function resolveVersion(id: string): VersionInfo | undefined {
  return VERSIONS.find((v) => v.id === id || v.label === id);
}
