# LaunchBoost RS — أداة تحسين بدء تشغيل تطبيقات ويندوز

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## انتظار أقل، وإنجاز أكثر.

**افتح LaunchBoost وصغّر النافذة.** شغّل برامجك وألعابك كالمعتاد. عندما يكون المعالج مشغولاً، يرفع Live Boost أولوية العمليات الجديدة المؤهلة لبضع ثوانٍ. لا حاجة لإضافة كل برنامج على حدة.

**[⬇ تنزيل لويندوز — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [الدليل الفني والاختبارات الفعلية](TECHNICAL.md)

**ابدأ بواجهة سطح المكتب:** فك ضغط ملف ZIP وانقر نقراً مزدوجاً على `launchboost-gui.exe`. لا حاجة إلى Python أو الطرفية. [دليل الواجهة](GUI.md). · [شاهد واجهة ويندوز](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## لماذا تجربها؟

- قياس وقت فتح التطبيقات.
- تجهيز ملفات التطبيقات المختارة مسبقًا.
- مقارنة النتائج قبل التجربة وبعدها.
- مجانية ومفتوحة المصدر بلغة Rust، دون تغييرات دائمة أو خدمة في الخلفية.

## ابدأ الآن

نزّل ملف ZIP لويندوز 64 بت من الرابط أعلاه وفك ضغطه. افتح PowerShell في المجلد واستبدل المسار وأغلق التطبيق بين الاختبارات.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

قِس أولًا ثم جرّب تجهيز الملفات وقارن. راجع الدليل الفني للألعاب والمعايرة التكيفية.

## ادعم المشروع

إذا أعجبتك الأداة، **امنحها نجمة ⭐ على GitHub**. جرّبها وشارك قياساتك واقترح تحسينات أو ساهم بالكود.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [إرسال ملاحظات](https://github.com/Amirshaye/launchboost-rs/issues/new) · [المساهمة](CONTRIBUTING.md)

---

مشروع تجريبي بسطر الأوامر؛ تختلف النتائج بحسب الجهاز والتطبيق.

[الدليل الفني والاختبارات الفعلية](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
