export type ThemeId = 'indigo' | 'dark' | 'neon' | 'sunset' | 'emerald' | 'crimson';

export interface ThemeOption {
  id: ThemeId;
  name: string;
  subtitle: string;
  swatches: [string, string, string];
}

export const THEMES: ThemeOption[] = [
  {
    id: 'indigo',
    name: 'Índigo (Predeterminado)',
    subtitle: 'Mac Seamless violeta y magenta clásico',
    swatches: ['#160b2e', '#c04bff', '#d926aa'],
  },
  {
    id: 'dark',
    name: 'Dark Mode · Arena',
    subtitle: 'Obsidiana neutra de cabina con acento cian',
    swatches: ['#0a0d14', '#2bd4ff', '#38bdf8'],
  },
  {
    id: 'neon',
    name: 'Cyber Neon',
    subtitle: 'Azul medianoche con neón turquesa y rosa',
    swatches: ['#07061a', '#00f5d4', '#ff2a85'],
  },
  {
    id: 'sunset',
    name: 'Sunset Club',
    subtitle: 'Ciruela cálido con ámbar y coral',
    swatches: ['#1c0c15', '#ff7a18', '#ff2e63'],
  },
  {
    id: 'emerald',
    name: 'Emerald Matrix',
    subtitle: 'Verde bosque oscuro con destellos esmeralda',
    swatches: ['#061612', '#10b981', '#2dd4bf'],
  },
  {
    id: 'crimson',
    name: 'Crimson Stage',
    subtitle: 'Burdeos escénico con acento rubí',
    swatches: ['#19080d', '#f43f5e', '#fb7185'],
  },
];

const THEME_STORAGE_KEY = 'osvj.theme';

export function loadSavedTheme(): ThemeId {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    if (saved && THEMES.some((t) => t.id === saved)) {
      return saved as ThemeId;
    }
  } catch {
    // ignore storage errors
  }
  return 'indigo';
}

export function saveTheme(id: ThemeId): void {
  try {
    localStorage.setItem(THEME_STORAGE_KEY, id);
  } catch {
    // ignore storage errors
  }
}
