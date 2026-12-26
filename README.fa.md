# LaunchBoost RS — فارسی

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> پروفایلر زمان اجرای برنامه و موتور آزمایشی آماده‌سازی کش ویندوز، نوشته‌شده با Rust و بدون وابستگی خارجی. هدف این پروژه اندازه‌گیری و کاهش تأخیر واقعی اجراست، نه دستکاری نمایشی سیستم.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## امکانات

پیش‌خواندن فایل اجرایی، فایل‌های انتخابی و DLLهای مجاور بدون اجرای آنها؛ محدودیت حجمی، زمانی و تعداد فایل؛ سقف وابسته به RAM آزاد ویندوز؛ اندازه‌گیری اولین پنجره قابل مشاهده یا پایان موفق فرایند؛ گزارش JSON و CSV. بدون درایور، تزریق کد، تغییر رجیستری یا Anti-Cheat، تخلیه کش و بستن اجباری برنامه.

## شروع سریع

مسیر واقعی برنامه را جایگزین نمونه کنید. حالت آماده‌سازی فقط کش را گرم می‌کند و برنامه را باز نمی‌کند.

```powershell
cargo build --release --locked
.\target\release\launchboost.exe --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --warm --neighbors --mode window -- "C:\Path\App.exe"
.\target\release\launchboost.exe --prepare-only --neighbors -- "C:\Path\App.exe"
```
```powershell
cargo test --locked
cargo clippy --locked --all-targets
python smoke_test.py target/release/launchboost.exe
python benchmark.py --tool target/release/launchboost.exe --pairs 8
```

## تست و بنچمارک

نتایج Windows Server 2025 (۸ جفت آزمایش برای هر مورد، کش کنترل‌نشده و گرم/ترکیبی). عدد مثبت بهبود است و عدد منفی یعنی کندتر شدن. زمان کل شامل آماده‌سازی است.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## محدودیت‌ها

این نسخه آزمایشی است، نه شتاب‌دهنده تضمینی برای تمام برنامه‌ها. اولین پنجره الزاماً آمادگی کامل نیست؛ بازی‌ها، برنامه‌های گرافیکی تجاری و شروع سرد روی سخت‌افزار واقعی هنوز تست نشده‌اند. کش می‌تواند توسط سیستم پاک شود و پیش‌خواندن همزمان ممکن است کندتر باشد. هنوز یادگیری خودکار الگوهای استفاده یا سرویس پس‌زمینه ندارد. فایل محلی و مورد اعتماد انتخاب کنید؛ مهلت خواندن همکارانه است. برای آزمایش دقیق برنامه را بین اجراها کاملاً ببندید.

## مشارکت و مجوز

MIT. بهبودها باید با نسخه نرم‌افزار، مشخصات سخت‌افزار، وضعیت کش و نتایج قابل تکرار گزارش شوند؛ ادعای بهبود همگانی نداریم.
