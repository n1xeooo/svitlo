//! Interface texts: Ukrainian, English, Russian.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Uk,
    En,
    Ru,
}

pub const LANGS: [(Lang, &str); 3] = [(Lang::Uk, "Українська"), (Lang::En, "English"), (Lang::Ru, "Русский")];

pub struct Strings {
    pub power_on: &'static str,
    pub power_off: &'static str,
    pub no_data: &'static str,
    pub until: &'static str,
    pub now: &'static str,
    pub tomorrow: &'static str,
    pub no_outages_until: &'static str,
    pub off_until_at_least: &'static str,
    pub today_total: &'static str,
    pub no_outages_today: &'static str,
    pub updated: &'static str,
    pub emergency: &'static str,
    pub loading: &'static str,
    pub offline: &'static str,
    pub bad_key: &'static str,
    pub queue_gone: &'static str,
    pub rate_limit: &'static str,
    pub server: &'static str,
    pub queue: &'static str,
    pub region: &'static str,
    pub place: &'static str,
    pub version: &'static str,
    pub updated_title: &'static str,
    pub update_check: &'static str,
    pub update_checking: &'static str,
    pub update_latest: &'static str,
    pub update_failed: &'static str,
    pub places_loading: &'static str,
    pub language: &'static str,
    pub menu_refresh: &'static str,
    pub menu_autostart: &'static str,
    pub menu_exit: &'static str,
    pub railway: &'static str,
    pub config_broken: &'static str,
    pub menu_settings: &'static str,
    pub settings: &'static str,
    pub theme: &'static str,
    pub theme_auto: &'static str,
    pub theme_light: &'static str,
    pub theme_dark: &'static str,
    pub notifications: &'static str,
    pub notify_enabled: &'static str,
    pub notify_before_off: &'static str,
    pub notify_before_on: &'static str,
    pub notify_emergency: &'static str,
    pub notify_test: &'static str,
    pub notify_blocked: &'static str,
    pub notify_open_windows: &'static str,
    pub emergency_started: &'static str,
    pub emergency_started_body: &'static str,
    pub emergency_ended: &'static str,
    pub emergency_ended_body: &'static str,
    pub test_title: &'static str,
    pub test_body: &'static str,
    pub refresh_every: &'static str,
}

static UK: Strings = Strings {
    power_on: "Світло є",
    power_off: "Світла немає",
    no_data: "Немає даних",
    until: "до",
    now: "Зараз",
    tomorrow: "Завтра",
    no_outages_until: "Вимкнень за графіком немає щонайменше до",
    off_until_at_least: "Світла не буде щонайменше до",
    today_total: "Сьогодні без світла:",
    no_outages_today: "Сьогодні вимкнень немає",
    updated: "Оновлено",
    emergency: "Екстрені відключення: графік може не діяти",
    loading: "Завантаження графіка…",
    offline: "Немає зв’язку з сервером. Спробуємо ще раз за 3 хвилини",
    bad_key: "Сервер не прийняв ключ програми. Дочекайтеся оновлення",
    queue_gone: "Такої черги більше немає. Виберіть іншу в налаштуваннях",
    rate_limit: "Вичерпано ліміт запитів до сервера",
    server: "Сервер відповів з помилкою. Спробуємо ще раз за 3 хвилини",
    queue: "черга",
    region: "Полтавська область",
    place: "Черга",
    version: "Версія",
    updated_title: "Svitlo оновлено",
    update_check: "Перевірити оновлення",
    update_checking: "перевіряємо…",
    update_latest: "це остання версія",
    update_failed: "не вдалося перевірити",
    places_loading: "Список завантажується…",
    language: "Мова",
    menu_refresh: "Оновити зараз",
    menu_autostart: "Запускати разом з Windows",
    menu_exit: "Вийти",
    railway: "Укрзалізниця",
    config_broken: "Не вдалося прочитати файл налаштувань. Виправте або видаліть його:",
    menu_settings: "Налаштування…",
    settings: "Налаштування Svitlo",
    theme: "Тема",
    theme_auto: "Як у Windows",
    theme_light: "Світла",
    theme_dark: "Темна",
    notifications: "Сповіщення",
    notify_enabled: "Показувати сповіщення",
    notify_before_off: "Перед вимкненням",
    notify_before_on: "Перед увімкненням",
    notify_emergency: "Аварійні відключення",
    notify_test: "Показати пробне сповіщення",
    notify_blocked: "Сповіщення Svitlo вимкнено в параметрах Windows",
    notify_open_windows: "Відкрити параметри Windows",
    emergency_started: "Аварійні відключення",
    emergency_started_body: "Графік може не діяти: світло можуть вимкнути будь-коли",
    emergency_ended: "Аварійні відключення скасовано",
    emergency_ended_body: "Знову діє звичайний графік",
    test_title: "Пробне сповіщення",
    test_body: "Так виглядатимуть нагадування про світло",
    refresh_every: "Інтервал оновлення графіка",
};

static EN: Strings = Strings {
    power_on: "Power is on",
    power_off: "Power is off",
    no_data: "No data",
    until: "until",
    now: "Now",
    tomorrow: "Tomorrow",
    no_outages_until: "No scheduled outages until at least",
    off_until_at_least: "Power stays off until at least",
    today_total: "Without power today:",
    no_outages_today: "No outages today",
    updated: "Updated",
    emergency: "Emergency outages: the schedule may not apply",
    loading: "Loading the schedule…",
    offline: "Can’t reach the server. Trying again in 3 minutes",
    bad_key: "The server rejected the app’s key. Wait for an update",
    queue_gone: "This queue no longer exists. Choose another in the settings",
    rate_limit: "The server’s request limit is used up",
    server: "The server returned an error. Trying again in 3 minutes",
    queue: "queue",
    region: "Poltava region",
    place: "Queue",
    version: "Version",
    updated_title: "Svitlo has been updated",
    update_check: "Check for updates",
    update_checking: "checking…",
    update_latest: "this is the latest version",
    update_failed: "could not check",
    places_loading: "Loading the list…",
    language: "Language",
    menu_refresh: "Refresh now",
    menu_autostart: "Start with Windows",
    menu_exit: "Quit",
    railway: "Ukrainian Railways",
    config_broken: "The settings file could not be read. Fix or delete it:",
    menu_settings: "Settings…",
    settings: "Svitlo settings",
    theme: "Theme",
    theme_auto: "Same as Windows",
    theme_light: "Light",
    theme_dark: "Dark",
    notifications: "Notifications",
    notify_enabled: "Show notifications",
    notify_before_off: "Before power off",
    notify_before_on: "Before power on",
    notify_emergency: "Emergency outages",
    notify_test: "Show a test notification",
    notify_blocked: "Svitlo notifications are off in Windows settings",
    notify_open_windows: "Open Windows settings",
    emergency_started: "Emergency outages",
    emergency_started_body: "The schedule may not apply: power can go off at any time",
    emergency_ended: "Emergency outages are over",
    emergency_ended_body: "The regular schedule applies again",
    test_title: "Test notification",
    test_body: "Power reminders will look like this",
    refresh_every: "Schedule refresh interval",
};

static RU: Strings = Strings {
    power_on: "Свет есть",
    power_off: "Света нет",
    no_data: "Нет данных",
    until: "до",
    now: "Сейчас",
    tomorrow: "Завтра",
    no_outages_until: "Отключений по графику нет как минимум до",
    off_until_at_least: "Света не будет как минимум до",
    today_total: "Сегодня без света:",
    no_outages_today: "Сегодня отключений нет",
    updated: "Обновлено",
    emergency: "Экстренные отключения: график может не действовать",
    loading: "Загрузка графика…",
    offline: "Нет связи с сервером. Повторим через 3 минуты",
    bad_key: "Сервер не принял ключ программы. Дождитесь обновления",
    queue_gone: "Такой очереди больше нет. Выберите другую в настройках",
    rate_limit: "Исчерпан лимит запросов к серверу",
    server: "Сервер ответил с ошибкой. Повторим через 3 минуты",
    queue: "очередь",
    region: "Полтавская область",
    place: "Очередь",
    version: "Версия",
    updated_title: "Svitlo обновлён",
    update_check: "Проверить обновления",
    update_checking: "проверяем…",
    update_latest: "это последняя версия",
    update_failed: "не удалось проверить",
    places_loading: "Список загружается…",
    language: "Язык",
    menu_refresh: "Обновить сейчас",
    menu_autostart: "Запускать вместе с Windows",
    menu_exit: "Выйти",
    railway: "Укрзализныця",
    config_broken: "Не удалось прочитать файл настроек. Исправьте или удалите его:",
    menu_settings: "Настройки…",
    settings: "Настройки Svitlo",
    theme: "Тема",
    theme_auto: "Как в Windows",
    theme_light: "Светлая",
    theme_dark: "Тёмная",
    notifications: "Уведомления",
    notify_enabled: "Показывать уведомления",
    notify_before_off: "Перед отключением",
    notify_before_on: "Перед включением",
    notify_emergency: "Аварийные отключения",
    notify_test: "Показать пробное уведомление",
    notify_blocked: "Уведомления Svitlo выключены в параметрах Windows",
    notify_open_windows: "Открыть параметры Windows",
    emergency_started: "Аварийные отключения",
    emergency_started_body: "График может не действовать: свет могут отключить в любой момент",
    emergency_ended: "Аварийные отключения отменены",
    emergency_ended_body: "Снова действует обычный график",
    test_title: "Пробное уведомление",
    test_body: "Так будут выглядеть напоминания о свете",
    refresh_every: "Интервал обновления графика",
};

impl Lang {
    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::Uk => &UK,
            Lang::En => &EN,
            Lang::Ru => &RU,
        }
    }

    /// "8 год 24 хв"; under a minute, seconds.
    pub fn duration(self, secs: i64) -> String {
        let (h, m, s) = match self {
            Lang::Uk => (" год", " хв", " с"),
            Lang::En => ("h", "m", "s"),
            Lang::Ru => (" ч", " мин", " с"),
        };
        let secs = secs.max(0);
        match (secs / 3600, secs / 60 % 60) {
            (0, 0) => format!("{secs}{s}"),
            (0, mm) => format!("{mm}{m}"),
            (hh, 0) => format!("{hh}{h}"),
            (hh, mm) => format!("{hh}{h} {mm}{m}"),
        }
    }

    /// "Вимкнення о 09:00, через 8 год 24 хв"
    pub fn next_change(self, on: bool, at: &str, left: &str) -> String {
        match (self, on) {
            (Lang::Uk, true) => format!("Вимкнення о {at}, через {left}"),
            (Lang::Uk, false) => format!("Увімкнення о {at}, через {left}"),
            (Lang::En, true) => format!("Goes off at {at}, in {left}"),
            (Lang::En, false) => format!("Back on at {at}, in {left}"),
            (Lang::Ru, true) => format!("Отключение в {at}, через {left}"),
            (Lang::Ru, false) => format!("Включение в {at}, через {left}"),
        }
    }

    /// Notification title: "Світло вимкнуть через 15 хв"
    pub fn soon(self, turns_on: bool, left: &str) -> String {
        match (self, turns_on) {
            (Lang::Uk, false) => format!("Світло вимкнуть через {left}"),
            (Lang::Uk, true) => format!("Світло увімкнуть через {left}"),
            (Lang::En, false) => format!("Power goes off in {left}"),
            (Lang::En, true) => format!("Power comes back in {left}"),
            (Lang::Ru, false) => format!("Свет отключат через {left}"),
            (Lang::Ru, true) => format!("Свет включат через {left}"),
        }
    }

    /// "За графіком о 09:00"
    pub fn scheduled_at(self, at: &str) -> String {
        match self {
            Lang::Uk => format!("За графіком о {at}"),
            Lang::En => format!("Scheduled for {at}"),
            Lang::Ru => format!("По графику в {at}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(Lang::Uk.duration(8 * 3600 + 24 * 60 + 59), "8 год 24 хв");
        assert_eq!(Lang::En.duration(7200), "2h");
        assert_eq!(Lang::Ru.duration(60), "1 мин");
        assert_eq!(Lang::Uk.duration(59), "59 с");
        assert_eq!(Lang::Uk.duration(-5), "0 с");
    }
}
