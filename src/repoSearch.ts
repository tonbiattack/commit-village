export interface NamedRepository {
  fullName: string;
}

/**
 * Filters repositories by whitespace-separated, case-insensitive terms.
 * All terms must appear somewhere in the full name. A blank query matches
 * nothing so callers can decide what to show before the user searches.
 */
export function searchRepositories<T extends NamedRepository>(repos: T[], query: string): T[] {
  const terms = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter((term) => term.length > 0);
  if (terms.length === 0) return [];
  return repos.filter((repo) => {
    const name = repo.fullName.toLowerCase();
    return terms.every((term) => name.includes(term));
  });
}
