/** Onboarding profile per Auth0 user: the brand, sector and starting area. */

type City = { id: string; name: string; center: [number, number]; zoom: number };

export const CITIES: City[] = [
  { id: "lleida", name: "Lleida", center: [0.6247, 41.614], zoom: 12.6 },
  { id: "barcelona", name: "Barcelona", center: [2.1686, 41.3874], zoom: 12.6 },
  { id: "girona", name: "Girona", center: [2.8214, 41.9794], zoom: 12.8 },
  { id: "tarragona", name: "Tarragona", center: [1.2445, 41.1189], zoom: 12.8 },
  { id: "reus", name: "Reus", center: [1.106, 41.156], zoom: 13 },
  { id: "mollerussa", name: "Mollerussa", center: [0.895, 41.631], zoom: 13.4 },
  { id: "balaguer", name: "Balaguer", center: [0.81, 41.79], zoom: 13.4 },
  { id: "tortosa", name: "Tortosa", center: [0.5216, 40.8125], zoom: 13 },
];

export type Profile = { brand: string; sector: string; city: string };

const key = (sub: string) => `expandia.profile.${sub}`;
/** Key used by earlier versions: read once so existing users keep their profile. */
const legacyKey = (sub: string) => `fw.profile.${sub}`;

export function loadProfile(sub: string | undefined): Profile | null {
  if (!sub) return null;
  try {
    const raw = localStorage.getItem(key(sub)) ?? localStorage.getItem(legacyKey(sub));
    const p = raw ? (JSON.parse(raw) as Profile) : null;
    return p && p.sector ? p : null;
  } catch {
    return null;
  }
}

export function saveProfile(sub: string | undefined, p: Profile) {
  if (!sub) return;
  try {
    localStorage.setItem(key(sub), JSON.stringify(p));
  } catch {
    // No storage available: the profile lives in memory for this session.
  }
}

export function cityById(id: string): City {
  return CITIES.find((c) => c.id === id) ?? CITIES[0];
}
