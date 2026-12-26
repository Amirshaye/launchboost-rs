# LaunchBoost RS — ابزار بهینه‌سازی اجرای برنامه‌های ویندوز

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## کمتر منتظر بمان، بیشتر به کارهایت برس.

دوست داری برنامه‌های ویندوز سریع‌تر باز شوند؟ لانچ‌بوست زمان اجرا را اندازه می‌گیرد و کمک می‌کند بفهمی آماده‌سازی فایل‌های برنامه روی سیستم خودت چقدر مؤثر است.

**[⬇ دانلود برای ویندوز](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml)** · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [راهنمای فنی و بنچمارک واقعی](TECHNICAL.md)

## چرا امتحانش کنی؟

- اندازه‌گیری زمان باز شدن برنامه‌ها.
- آماده‌سازی فایل‌های برنامه پیش از اجرا.
- مقایسه سرعت قبل و بعد روی سیستم خودت.
- رایگان، متن‌باز و ساخته‌شده با Rust؛ بدون تغییر دائمی سیستم یا سرویس پس‌زمینه.

## شروع کار

آخرین [بیلد موفق](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) را باز کن، فایل ویندوز را از Artifacts دانلود و استخراج کن (ممکن است ورود به گیت‌هاب لازم باشد). PowerShell را در پوشه باز کن و مسیر نمونه را با فایل اجرایی برنامه جایگزین کن؛ بین تست‌ها برنامه را ببند.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

اول زمان اجرای عادی را بسنج؛ بعد آماده‌سازی را امتحان و مقایسه کن. راهنمای تست بازی و حالت تطبیقی در مستندات فنی است.

## از پروژه حمایت کن

اگر لانچ‌بوست به نظرت کاربردی است، **با یک Star ⭐ در گیت‌هاب از پروژه حمایت کن.** امتحانش کن، نتایج واقعی‌ات را به اشتراک بگذار، پیشنهاد بده یا در توسعه مشارکت کن. هر تست واقعی به بهتر شدن ابزار کمک می‌کند.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [ارسال بازخورد](https://github.com/Amirshaye/launchboost-rs/issues/new) · [مشارکت در توسعه](CONTRIBUTING.md)

---

پروژه آزمایشی خط فرمان است؛ نتیجه به برنامه و سیستم بستگی دارد.

[راهنمای فنی و بنچمارک واقعی](TECHNICAL.md) · [MIT](LICENSE)
