const en = {
  games: "Games",
  settings: "Settings",
  navigation: "Navigation",
  resize: "Navigation width",
  empty: "No games yet",
  description: "Your saved chess games will appear here.",
  about: "About Tempo",
  version: "Version",
  platform: "Platform",
  loading: "Loading…",
  error: "Could not load application details.",
  retry: "Try again",
  dark: "Dark theme",
  light: "Light theme",
};

const ru: Partial<typeof en> = {
  games: "Партии",
  settings: "Настройки",
  navigation: "Навигация",
  resize: "Ширина навигации",
  empty: "Пока нет партий",
  description: "Здесь появятся ваши сохранённые шахматные партии.",
  about: "О приложении Tempo",
  version: "Версия",
  platform: "Платформа",
  loading: "Загрузка…",
  error: "Не удалось получить сведения о приложении.",
  retry: "Повторить",
  dark: "Тёмная тема",
  light: "Светлая тема",
};

export const text =
  document.documentElement.lang === "en" ? en : { ...en, ...ru };
