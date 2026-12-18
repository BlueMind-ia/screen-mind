//! Idiomas de la interfaz: español, inglés, portugués, alemán, francés, chino y árabe.

use std::sync::atomic::{AtomicUsize, Ordering};

pub const LANG_COUNT: usize = 7;
/// Nombre de cada idioma en su propio idioma.
pub const LANG_NAMES: [&str; LANG_COUNT] = ["Español", "English", "Português", "Deutsch", "Français", "中文", "العربية"];
/// Índice del árabe (escritura de derecha a izquierda).
pub const LANG_AR: usize = 6;

static CURRENT: AtomicUsize = AtomicUsize::new(0);

pub fn set(l: usize) {
    CURRENT.store(l.min(LANG_COUNT - 1), Ordering::Relaxed);
}

pub fn current() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

pub fn is_rtl() -> bool {
    current() == LANG_AR
}

/// Idioma del sistema (para la primera vez que se abre el programa).
pub fn detect() -> usize {
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3FF;
    match id {
        0x0A => 0,
        0x09 => 1,
        0x16 => 2,
        0x07 => 3,
        0x0C => 4,
        0x04 => 5,
        0x01 => 6,
        _ => 1,
    }
}

macro_rules! strings {
    ($($k:ident => [$es:expr, $en:expr, $pt:expr, $de:expr, $fr:expr, $zh:expr, $ar:expr]),* $(,)?) => {
        #[derive(Clone, Copy)]
        #[allow(dead_code)]
        pub enum T { $($k),* }
        const TABLE: &[[&str; LANG_COUNT]] = &[ $([$es, $en, $pt, $de, $fr, $zh, $ar]),* ];
    };
}

strings! {
    Tagline => ["Grabador de pantalla y audio", "Screen & audio recorder", "Gravador de tela e áudio", "Bildschirm- und Audiorekorder", "Enregistreur d'écran et audio", "屏幕与音频录制", "مسجّل الشاشة والصوت"],
    CardVideo => ["Video", "Video", "Vídeo", "Video", "Vidéo", "视频", "الفيديو"],
    CardAudio => ["Audio", "Audio", "Áudio", "Audio", "Audio", "音频", "الصوت"],
    CardFolder => ["Carpeta de destino", "Save to", "Pasta de destino", "Zielordner", "Dossier de destination", "保存位置", "مجلد الحفظ"],
    CardKeys => ["Atajos de teclado", "Keyboard shortcuts", "Atalhos de teclado", "Tastenkürzel", "Raccourcis clavier", "快捷键", "اختصارات لوحة المفاتيح"],
    CardOptions => ["Opciones", "Options", "Opções", "Optionen", "Options", "选项", "خيارات"],
    Resolution => ["Resolución", "Resolution", "Resolução", "Auflösung", "Résolution", "分辨率", "الدقة"],
    Fps => ["Cuadros por segundo", "Frame rate", "Quadros por segundo", "Bildrate", "Images par seconde", "帧率", "معدل الإطارات"],
    Quality => ["Calidad", "Quality", "Qualidade", "Qualität", "Qualité", "画质", "الجودة"],
    Display => ["Pantalla", "Display", "Tela", "Bildschirm", "Écran", "显示器", "الشاشة"],
    WhatRec => ["Qué grabar", "Record", "O que gravar", "Aufnahme", "Capture", "录制内容", "ما يتم تسجيله"],
    Countdown => ["Cuenta regresiva", "Countdown", "Contagem regressiva", "Countdown", "Compte à rebours", "倒计时", "العد التنازلي"],
    ModeFull => ["Pantalla completa", "Full screen", "Tela inteira", "Ganzer Bildschirm", "Plein écran", "全屏", "ملء الشاشة"],
    ModeAreas => ["Áreas con el mouse", "Areas with mouse", "Áreas com o mouse", "Bereiche mit Maus", "Zones à la souris", "鼠标选区", "مناطق بالماوس"],
    Cursor => ["Grabar el cursor del mouse", "Record the mouse cursor", "Gravar o cursor do mouse", "Mauszeiger aufnehmen", "Enregistrer le curseur", "录制鼠标指针", "تسجيل مؤشر الماوس"],
    QLow => ["Baja", "Low", "Baixa", "Niedrig", "Faible", "低", "منخفضة"],
    QMed => ["Media", "Medium", "Média", "Mittel", "Moyenne", "中", "متوسطة"],
    QHigh => ["Alta", "High", "Alta", "Hoch", "Élevée", "高", "عالية"],
    QMax => ["Máxima", "Maximum", "Máxima", "Maximal", "Maximale", "最高", "قصوى"],
    NoCountdown => ["Sin cuenta regresiva", "No countdown", "Sem contagem", "Kein Countdown", "Sans compte à rebours", "无倒计时", "بدون عد تنازلي"],
    Seconds => ["{0} segundos", "{0} seconds", "{0} segundos", "{0} Sekunden", "{0} secondes", "{0} 秒", "{0} ثوانٍ"],
    DisplayN => ["Pantalla {0} · {1}", "Display {0} · {1}", "Tela {0} · {1}", "Bildschirm {0} · {1}", "Écran {0} · {1}", "显示器 {0} · {1}", "الشاشة {0} · {1}"],
    MainDisplay => ["Pantalla principal", "Main display", "Tela principal", "Hauptbildschirm", "Écran principal", "主显示器", "الشاشة الرئيسية"],
    DeskAudio => ["Audio del escritorio", "Desktop audio", "Áudio do computador", "Desktop-Audio", "Audio du bureau", "桌面音频", "صوت سطح المكتب"],
    Mic => ["Micrófono", "Microphone", "Microfone", "Mikrofon", "Microphone", "麦克风", "الميكروفون"],
    DeskHint => ["Todo lo que suena en tu PC", "Everything playing on your PC", "Tudo o que toca no seu PC", "Alles, was auf deinem PC läuft", "Tout ce qui joue sur votre PC", "电脑播放的所有声音", "كل ما يُشغَّل على جهازك"],
    MicHint => ["Hablá: la barra muestra tu volumen en vivo", "Speak: the bar shows your volume live", "Fale: a barra mostra seu volume ao vivo", "Sprich: Die Anzeige zeigt deine Lautstärke live", "Parlez : la barre affiche votre volume en direct", "说话试试:音量条实时显示", "تحدّث: يعرض الشريط مستوى صوتك مباشرة"],
    Browse => ["Examinar…", "Browse…", "Procurar…", "Wählen…", "Parcourir…", "浏览…", "استعراض…"],
    Open => ["Abrir", "Open", "Abrir", "Öffnen", "Ouvrir", "打开", "فتح"],
    HkRecord => ["Grabar / detener", "Record / stop", "Gravar / parar", "Aufnehmen / Stopp", "Enregistrer / arrêter", "录制 / 停止", "تسجيل / إيقاف"],
    HkPause => ["Pausar / reanudar", "Pause / resume", "Pausar / retomar", "Pause / Fortsetzen", "Pause / reprendre", "暂停 / 继续", "إيقاف مؤقت"],
    HkShot => ["Captura de pantalla", "Screenshot", "Captura de tela", "Screenshot", "Capture d'écran", "截图", "لقطة شاشة"],
    HkRegion => ["Captura de áreas", "Area screenshot", "Captura de áreas", "Bereichs-Screenshot", "Capture de zones", "区域截图", "لقطة مناطق"],
    PressKeys => ["Presioná las teclas…", "Press the keys…", "Pressione as teclas…", "Tasten drücken…", "Appuyez sur les touches…", "请按下按键…", "اضغط المفاتيح…"],
    OptClip => ["Copiar capturas al portapapeles", "Copy screenshots to clipboard", "Copiar capturas para a área de transferência", "Screenshots in die Zwischenablage kopieren", "Copier les captures dans le presse-papiers", "截图复制到剪贴板", "نسخ اللقطات إلى الحافظة"],
    OptSound => ["Sonido al terminar", "Sound when done", "Som ao terminar", "Ton am Ende", "Son à la fin", "完成时提示音", "صوت عند الانتهاء"],
    OptTray => ["Cerrar a la bandeja del sistema", "Close to the system tray", "Fechar para a bandeja do sistema", "In den Infobereich schließen", "Fermer dans la zone de notification", "关闭时最小化到托盘", "الإغلاق إلى شريط النظام"],
    OptHidden => ["Iniciar minimizado", "Start minimized", "Iniciar minimizado", "Minimiert starten", "Démarrer réduit", "启动时最小化", "البدء مصغّرًا"],
    BtnRec => ["Grabar", "Record", "Gravar", "Aufnehmen", "Enregistrer", "录制", "تسجيل"],
    BtnStop => ["Detener", "Stop", "Parar", "Stopp", "Arrêter", "停止", "إيقاف"],
    BtnPause => ["Pausar", "Pause", "Pausar", "Pause", "Pause", "暂停", "إيقاف مؤقت"],
    BtnResume => ["Reanudar", "Resume", "Retomar", "Fortsetzen", "Reprendre", "继续", "استئناف"],
    BtnShot => ["Captura", "Screenshot", "Captura", "Screenshot", "Capture", "截图", "لقطة"],
    BtnAreas => ["Captura de áreas", "Area screenshot", "Captura de áreas", "Bereiche", "Capture de zones", "区域截图", "لقطة مناطق"],
    Info => ["{0}×{1} · {2} fps · ≈ {3} Mbps · ≈ {4} MB por minuto", "{0}×{1} · {2} fps · ≈ {3} Mbps · ≈ {4} MB per minute", "{0}×{1} · {2} fps · ≈ {3} Mbps · ≈ {4} MB por minuto", "{0}×{1} · {2} fps · ≈ {3} Mbit/s · ≈ {4} MB pro Minute", "{0}×{1} · {2} i/s · ≈ {3} Mbit/s · ≈ {4} Mo par minute", "{0}×{1} · {2} fps · ≈ {3} Mbps · ≈ {4} MB/分钟", "{0}×{1} · {2} إطار/ث · ≈ {3} ميغابت/ث · ≈ {4} ميغابايت/دقيقة"],
    Ready => ["Listo. Elegí la calidad y presioná Grabar.", "Ready. Pick your settings and press Record.", "Pronto. Escolha a qualidade e toque em Gravar.", "Bereit. Wähle die Qualität und drücke Aufnehmen.", "Prêt. Choisissez la qualité et appuyez sur Enregistrer.", "就绪。选择画质后点击录制。", "جاهز. اختر الجودة ثم اضغط تسجيل."],
    Recording => ["Grabando", "Recording", "Gravando", "Aufnahme läuft", "Enregistrement", "录制中", "جارٍ التسجيل"],
    PausedS => ["En pausa", "Paused", "Em pausa", "Pausiert", "En pause", "已暂停", "متوقف مؤقتًا"],
    Frames => ["{0} cuadros", "{0} frames", "{0} quadros", "{0} Bilder", "{0} images", "{0} 帧", "{0} إطار"],
    Lost => ["perdidos: {0}", "dropped: {0}", "perdidos: {0}", "verworfen: {0}", "perdues : {0}", "丢帧:{0}", "مفقودة: {0}"],
    AreasN => ["{0} áreas", "{0} areas", "{0} áreas", "{0} Bereiche", "{0} zones", "{0} 个区域", "{0} مناطق"],
    StartsIn => ["Empieza en {0}…", "Starting in {0}…", "Começa em {0}…", "Start in {0}…", "Début dans {0}…", "{0} 秒后开始…", "يبدأ خلال {0}…"],
    CountdownCancel => ["Cuenta regresiva cancelada.", "Countdown cancelled.", "Contagem cancelada.", "Countdown abgebrochen.", "Compte à rebours annulé.", "已取消倒计时。", "أُلغي العد التنازلي."],
    SavedVideo => ["Guardado: {0} ({1} MB)", "Saved: {0} ({1} MB)", "Salvo: {0} ({1} MB)", "Gespeichert: {0} ({1} MB)", "Enregistré : {0} ({1} Mo)", "已保存:{0}({1} MB)", "تم الحفظ: {0} ({1} ميغابايت)"],
    SavedVideos => ["Guardados {0} videos en {1} ({2} MB en total)", "Saved {0} videos in {1} ({2} MB total)", "{0} vídeos salvos em {1} ({2} MB no total)", "{0} Videos in {1} gespeichert ({2} MB gesamt)", "{0} vidéos enregistrées dans {1} ({2} Mo au total)", "已在 {1} 保存 {0} 个视频(共 {2} MB)", "تم حفظ {0} فيديو في {1} (الإجمالي {2} ميغابايت)"],
    SaveErr => ["Error al guardar el video: {0}", "Could not save the video: {0}", "Erro ao salvar o vídeo: {0}", "Video konnte nicht gespeichert werden: {0}", "Impossible d'enregistrer la vidéo : {0}", "保存视频失败:{0}", "تعذّر حفظ الفيديو: {0}"],
    StartErr => ["No se pudo iniciar la grabación: {0}", "Could not start recording: {0}", "Não foi possível iniciar a gravação: {0}", "Aufnahme konnte nicht gestartet werden: {0}", "Impossible de démarrer l'enregistrement : {0}", "无法开始录制:{0}", "تعذّر بدء التسجيل: {0}"],
    NoScreen => ["No se encontró ninguna pantalla para grabar.", "No screen found to record.", "Nenhuma tela encontrada para gravar.", "Kein Bildschirm zum Aufnehmen gefunden.", "Aucun écran à enregistrer.", "未找到可录制的屏幕。", "لم يتم العثور على شاشة للتسجيل."],
    AreasSmall => ["Las áreas elegidas son demasiado pequeñas o están fuera de las pantallas.", "The selected areas are too small or off-screen.", "As áreas escolhidas são muito pequenas ou estão fora das telas.", "Die gewählten Bereiche sind zu klein oder außerhalb der Bildschirme.", "Les zones choisies sont trop petites ou hors écran.", "所选区域过小或超出屏幕。", "المناطق المحددة صغيرة جدًا أو خارج الشاشات."],
    ShotSaved => ["Captura guardada: {0} (capturada en {1} ms, guardada en {2} ms)", "Screenshot saved: {0} (captured in {1} ms, saved in {2} ms)", "Captura salva: {0} (capturada em {1} ms, salva em {2} ms)", "Screenshot gespeichert: {0} (erfasst in {1} ms, gespeichert in {2} ms)", "Capture enregistrée : {0} (prise en {1} ms, enregistrée en {2} ms)", "截图已保存:{0}(截取 {1} 毫秒,保存 {2} 毫秒)", "تم حفظ اللقطة: {0} (التقاط {1} مللي ثانية، حفظ {2} مللي ثانية)"],
    ShotErr => ["No se pudo guardar la captura: {0}", "Could not save the screenshot: {0}", "Não foi possível salvar a captura: {0}", "Screenshot konnte nicht gespeichert werden: {0}", "Impossible d'enregistrer la capture : {0}", "无法保存截图:{0}", "تعذّر حفظ اللقطة: {0}"],
    ShotCopied => [" · copiada al portapapeles", " · copied to clipboard", " · copiada para a área de transferência", " · in die Zwischenablage kopiert", " · copiée dans le presse-papiers", " · 已复制到剪贴板", " · نُسخت إلى الحافظة"],
    ShotCopyFail => [" · no se pudo copiar al portapapeles", " · could not copy to clipboard", " · não foi possível copiar", " · Kopieren fehlgeschlagen", " · copie impossible", " · 复制到剪贴板失败", " · تعذّر النسخ إلى الحافظة"],
    GrabErr => ["No se pudo capturar la pantalla: {0}", "Could not capture the screen: {0}", "Não foi possível capturar a tela: {0}", "Bildschirm konnte nicht erfasst werden: {0}", "Impossible de capturer l'écran : {0}", "无法截取屏幕:{0}", "تعذّر التقاط الشاشة: {0}"],
    RegionGrabErr => ["No se pudo capturar la pantalla para elegir las áreas.", "Could not capture the screen to pick areas.", "Não foi possível capturar a tela para escolher as áreas.", "Bildschirm konnte für die Bereichsauswahl nicht erfasst werden.", "Impossible de capturer l'écran pour choisir les zones.", "无法截取屏幕以选择区域。", "تعذّر التقاط الشاشة لاختيار المناطق."],
    HotkeyBusy => ["Atajo en uso por otro programa: {0}. Elegí otra combinación.", "Shortcut already used by another program: {0}. Choose another one.", "Atalho em uso por outro programa: {0}. Escolha outra combinação.", "Tastenkürzel von einem anderen Programm belegt: {0}. Wähle eine andere Kombination.", "Raccourci déjà utilisé par un autre programme : {0}. Choisissez-en un autre.", "快捷键已被其他程序占用:{0}。请换一个组合。", "الاختصار مستخدم في برنامج آخر: {0}. اختر تركيبة أخرى."],
    OvShotHelp => ["Captura: arrastrá para marcar un área (podés marcar varias)  ·  Enter / doble clic = aceptar  ·  clic derecho = deshacer  ·  Esc = cancelar", "Screenshot: drag to mark an area (you can mark several)  ·  Enter / double-click = accept  ·  right-click = undo  ·  Esc = cancel", "Captura: arraste para marcar uma área (pode marcar várias)  ·  Enter / duplo clique = aceitar  ·  clique direito = desfazer  ·  Esc = cancelar", "Screenshot: Bereich aufziehen (mehrere möglich)  ·  Enter / Doppelklick = übernehmen  ·  Rechtsklick = rückgängig  ·  Esc = abbrechen", "Capture : faites glisser pour marquer une zone (plusieurs possibles)  ·  Entrée / double-clic = valider  ·  clic droit = annuler  ·  Échap = quitter", "截图:拖动鼠标框选区域(可框选多个)  ·  回车 / 双击 = 确定  ·  右键 = 撤销  ·  Esc = 取消", "لقطة: اسحب لتحديد منطقة (يمكنك تحديد عدة مناطق)  ·  Enter / نقر مزدوج = موافق  ·  نقر يمين = تراجع  ·  Esc = إلغاء"],
    OvRecHelp => ["Grabación: arrastrá para marcar un área (podés marcar varias)  ·  Enter / doble clic = aceptar  ·  clic derecho = deshacer  ·  Esc = cancelar", "Recording: drag to mark an area (you can mark several)  ·  Enter / double-click = accept  ·  right-click = undo  ·  Esc = cancel", "Gravação: arraste para marcar uma área (pode marcar várias)  ·  Enter / duplo clique = aceitar  ·  clique direito = desfazer  ·  Esc = cancelar", "Aufnahme: Bereich aufziehen (mehrere möglich)  ·  Enter / Doppelklick = übernehmen  ·  Rechtsklick = rückgängig  ·  Esc = abbrechen", "Enregistrement : faites glisser pour marquer une zone (plusieurs possibles)  ·  Entrée / double-clic = valider  ·  clic droit = annuler  ·  Échap = quitter", "录制:拖动鼠标框选区域(可框选多个)  ·  回车 / 双击 = 确定  ·  右键 = 撤销  ·  Esc = 取消", "تسجيل: اسحب لتحديد منطقة (يمكنك تحديد عدة مناطق)  ·  Enter / نقر مزدوج = موافق  ·  نقر يمين = تراجع  ·  Esc = إلغاء"],
    TrayOpen => ["Abrir Screen Mind", "Open Screen Mind", "Abrir o Screen Mind", "Screen Mind öffnen", "Ouvrir Screen Mind", "打开 Screen Mind", "فتح Screen Mind"],
    TrayStart => ["Iniciar grabación", "Start recording", "Iniciar gravação", "Aufnahme starten", "Démarrer l'enregistrement", "开始录制", "بدء التسجيل"],
    TrayStop => ["Detener grabación", "Stop recording", "Parar gravação", "Aufnahme beenden", "Arrêter l'enregistrement", "停止录制", "إيقاف التسجيل"],
    TrayExit => ["Salir", "Exit", "Sair", "Beenden", "Quitter", "退出", "خروج"],
    TrayRecTip => ["Screen Mind — grabando", "Screen Mind — recording", "Screen Mind — gravando", "Screen Mind — Aufnahme läuft", "Screen Mind — enregistrement", "Screen Mind — 录制中", "Screen Mind — جارٍ التسجيل"],
    Ram => ["RAM de Screen Mind: {0} MB (como en el Administrador de tareas)", "Screen Mind RAM: {0} MB (as in Task Manager)", "RAM do Screen Mind: {0} MB (como no Gerenciador de Tarefas)", "RAM von Screen Mind: {0} MB (wie im Task-Manager)", "RAM de Screen Mind : {0} Mo (comme dans le Gestionnaire des tâches)", "Screen Mind 内存:{0} MB(同任务管理器)", "ذاكرة Screen Mind: {0} ميغابايت (كما في مدير المهام)"],
}

pub fn tr(k: T) -> &'static str {
    TABLE[k as usize][current()]
}

/// Texto con marcadores `{0}`, `{1}`… reemplazados por `args`.
pub fn trf(k: T, args: &[String]) -> String {
    let mut s = tr(k).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{}}}", i), a);
    }
    s
}
