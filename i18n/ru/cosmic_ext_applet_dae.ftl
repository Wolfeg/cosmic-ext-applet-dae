app-title = dae Monitor
app-comment = Нативный апплет панели COSMIC для мониторинга и управления dae
app-keywords = COSMIC;dae;proxy;ebpf;network;прокси;

status-running = Работает
status-reloading = Перезагрузка...
status-suspended = Пауза
status-stopped = Остановлен
status-degraded = Деградация
status-offline = Недоступен
status-connecting = Подключение...

header-reload = Перезагрузить конфиг
header-web-ui = Открыть Web UI
header-settings = Настройки
header-back = Назад

traffic-download = Загрузка
traffic-upload = Отдача

resources-title = Ресурсы движка
resources-cpu = CPU
resources-rss = RSS
resources-cgroup = cgroup
resources-ebpf = eBPF
resources-oom = OOM

groups-title = Группы
groups-pinned = Закреплено
groups-empty = Группы не найдены
groups-members-loading = Загрузка нод...

availability-title = Доступность нод
availability-available = Доступны
availability-unavailable = Недоступны
availability-unknown = Неизвестно

outbounds-title = Outbound-ы
outbounds-empty = Нет данных по outbound
outbounds-errors = ош.

providers-title = Подписки
providers-refresh-all = Обновить все
providers-refresh = Обновить
providers-nodes = { $count ->
    [one] { $count } нода
    [few] { $count } ноды
   *[other] { $count } нод
}
providers-empty = Подписки не настроены
providers-ok = OK
providers-stale = Устарела
providers-unknown = Неизвестно
providers-error = Ошибка
providers-refreshing = Обновление...
providers-queued = В очереди

notices-title = События и ошибки
notices-clear = Очистить
notices-empty = Предупреждений и ошибок нет

settings-title = Настройки
settings-connection = Подключение
settings-api-url = URL API
settings-api-token = Bearer-токен
settings-token-env-hint = Переменная DAE_API_TOKEN задана и имеет приоритет
settings-web-ui-url = URL Web UI (необязательно)
settings-web-ui-hint = Если пусто, откроется URL API
settings-test = Проверить
settings-testing = Проверка...
settings-save = Сохранить
settings-saved = Настройки сохранены

settings-behavior = Поведение
settings-poll-interval = Интервал опроса
settings-panel-mode = Вид на панели
settings-panel-layout = Раскладка на панели
panel-layout-stacked = 2 строки
panel-layout-oneline = 1 строка
settings-panel-flag-only = Только флаг (если есть)
settings-panel-show-latency = Показывать задержку
settings-panel-group = Группа на панели
settings-panel-group-auto = Первая
settings-http-warning = Внимание: токен передаётся по HTTP без TLS
settings-invalid-url = Неверный URL (нужен http:// или https:// с хостом)
panel-mode-speed = Скорость
panel-mode-node = Нода
panel-mode-icon = Иконка

settings-widgets = Виджеты
widget-traffic = Трафик и sparkline
widget-resources = Ресурсы движка
widget-groups = Группы и ноды
widget-availability = Доступность нод
widget-outbounds = Использование outbound
widget-providers = Подписки
widget-notices = События и логи

action-reload-ok = Перезагрузка запущена
action-refresh-ok = Подписки обновлены
action-pin-ok = Нода закреплена
action-unpin-ok = Возвращён автовыбор
