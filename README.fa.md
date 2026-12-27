# LaunchBoost RS — ابزار بهینه‌سازی اجرای برنامه‌های ویندوز

[![Download Windows x64](https://img.shields.io/badge/Download-Windows%20x64-0078D4?style=for-the-badge)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)

[![Build](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) [![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Stars](https://img.shields.io/github/stars/Amirshaye/launchboost-rs?style=social)](https://github.com/Amirshaye/launchboost-rs/stargazers)

[English](README.md) · [فارسی](README.fa.md) · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [العربية](README.ar.md) · [Русский](README.ru.md) · [简体中文](README.zh.md) · [日本語](README.ja.md) · [Português](README.pt.md)

## کمتر منتظر بمان، بیشتر به کارهایت برس.

**LaunchBoost را باز و مینیمایز کن.** برنامه‌ها و بازی‌هایت را مثل همیشه اجرا کن. وقتی پردازنده شلوغ است، Live Boost برای چند ثانیه به اجراهای جدیدی که شرایط لازم را دارند اولویت بیشتری می‌دهد. لازم نیست برنامه یا بازی اضافه کنی. برای خاموش‌کردنش روی Live Boost بزن.

**[⬇ دانلود برای ویندوز — v0.2.9 (x64)](https://github.com/Amirshaye/launchboost-rs/releases/download/v0.2.9/LaunchBoost-Windows-x64.zip)** · [Releases](https://github.com/Amirshaye/launchboost-rs/releases) · **[⭐ GitHub](https://github.com/Amirshaye/launchboost-rs)** · [راهنمای فنی و بنچمارک واقعی](TECHNICAL.md)

**شروع با برنامه گرافیکی:** فایل ZIP را استخراج کنید و روی `launchboost-gui.exe` دوبار کلیک کنید. به پایتون یا ترمینال نیازی نیست. [راهنمای برنامه گرافیکی](GUI.md). · [نمای واقعی برنامه در ویندوز](GUI.md#actual-windows-interface)

![LaunchBoost RS v0.2.9 — Live Boost](docs/launchboost-v0.2.9-window.png)

## چرا امتحانش کنی؟

- اندازه‌گیری زمان باز شدن برنامه‌ها.
- آماده‌سازی فایل‌های برنامه پیش از اجرا.
- مقایسه سرعت قبل و بعد روی سیستم خودت.
- رایگان، متن‌باز و ساخته‌شده با Rust؛ بدون تغییر دائمی سیستم یا سرویس پس‌زمینه.

## تست اختیاری با خط فرمان

فایل ZIP ویندوز ۶۴ بیتی را از لینک بالا دانلود و استخراج کن. PowerShell را در همان پوشه باز کن و مسیر نمونه را با فایل اجرایی برنامه جایگزین کن؛ بین تست‌ها برنامه را ببند.

```powershell
.\launchboost.exe --mode window -- "C:\Path\App.exe"
.\launchboost.exe --warm --mode window -- "C:\Path\App.exe"
```

اول زمان اجرای عادی را بسنج؛ بعد آماده‌سازی را امتحان و مقایسه کن. راهنمای تست بازی و حالت تطبیقی در مستندات فنی است.

## از پروژه حمایت کن

اگر لانچ‌بوست به نظرت کاربردی است، **با یک Star ⭐ در گیت‌هاب از پروژه حمایت کن.** امتحانش کن، نتایج واقعی‌ات را به اشتراک بگذار، پیشنهاد بده یا در توسعه مشارکت کن. هر تست واقعی به بهتر شدن ابزار کمک می‌کند.

**[⭐ Star on GitHub](https://github.com/Amirshaye/launchboost-rs)** · [ارسال بازخورد](https://github.com/Amirshaye/launchboost-rs/issues/new) · [مشارکت در توسعه](CONTRIBUTING.md)

**[گزارش بنچمارک واقعی](https://github.com/Amirshaye/launchboost-rs/issues/new?template=benchmark-report.md)** را ثبت کنید؛ نتیجه سریع‌تر، بدون تغییر یا کندتر همگی ارزشمندند.

---

پروژهٔ گرافیکی و خط فرمان آزمایشی است؛ نتیجه به برنامه و سیستم بستگی دارد.

[راهنمای فنی و بنچمارک واقعی](TECHNICAL.md) · [MIT](LICENSE)

[Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)
