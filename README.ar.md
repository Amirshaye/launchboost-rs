# LaunchBoost RS — العربية

[![Build and benchmark](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/Amirshaye/launchboost-rs/actions/workflows/ci.yml) ![Rust](https://img.shields.io/badge/Rust-1.70%2B-orange) ![License](https://img.shields.io/badge/license-MIT-blue) ![Status](https://img.shields.io/badge/status-experimental-yellow)

[English](README.md) | [فارسی](README.fa.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md) | [العربية](README.ar.md) | [Русский](README.ru.md) | [简体中文](README.zh.md) | [日本語](README.ja.md) | [Português](README.pt.md)

> أداة تجريبية لقياس زمن تشغيل التطبيقات وتجهيز ذاكرة التخزين المؤقت في Windows، مكتوبة بلغة Rust دون تبعيات خارجية. الهدف قياس وتقليل التأخير الحقيقي.

```mermaid
flowchart LR
  A[Selected application] --> B{Cache preparation?}
  B -->|Yes| C[Bounded read-only prefetch]
  B -->|No| D[Launch]
  C --> D
  D --> E[Measure window or exit]
  E --> F[JSON / CSV]
```

## المزايا

قراءة مسبقة للملف التنفيذي والملفات المحددة ومكتبات DLL المجاورة دون تشغيلها؛ حدود للحجم والوقت وعدد الملفات؛ ميزانية حسب الذاكرة المتاحة في Windows؛ قياس أول نافذة مرئية أو انتهاء العملية بنجاح؛ تقارير JSON وCSV. دون برامج تشغيل أو حقن شيفرة أو تعديل سجل النظام أو مكافحة الغش أو مسح الذاكرة المؤقتة أو إنهاء قسري للتطبيقات.

## البدء السريع

استبدل المسار التجريبي بمسار ملف تنفيذي محلي موثوق. وضع التجهيز يهيئ الذاكرة المؤقتة فقط ولا يشغل التطبيق.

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

## الاختبارات والنتائج

Windows Server 2025 (ثمانية أزواج لكل حالة، ذاكرة مؤقتة غير مضبوطة، مختلطة/دافئة). القيم الموجبة تعني تحسناً والسالبة تباطؤاً. الوقت الإجمالي يتضمن التجهيز.

| Case | Baseline (ms) | Warm (ms) | Launch Δ | Total Δ |
| --- | ---: | ---: | ---: | ---: |
| Python + 32 MiB | 58.33 | 59.45 | −1.92% | −14.56% |
| cmd.exe | 11.83 | 11.90 | −0.61% | −3.42% |
| powershell.exe | 153.67 | 154.67 | −0.65% | −0.88% |
| whoami.exe | 12.31 | 12.01 | +2.43% | −1.67% |

[Raw benchmark logs & artifacts](https://github.com/Amirshaye/launchboost-rs/actions/runs/51998473139) · [MIT](LICENSE) · [Contributing](CONTRIBUTING.md)

## القيود

هذه نسخة تجريبية ولا تضمن تسريع جميع التطبيقات. ظهور أول نافذة لا يعني الجاهزية الكاملة؛ لم تختبر الألعاب أو التطبيقات الرسومية التجارية أو التشغيل البارد على أجهزة حقيقية بعد. قد يزيل النظام البيانات المؤقتة وقد تزيد التهيئة المتزامنة زمن التشغيل. لا يوجد بعد تعلم تلقائي لأنماط الاستخدام أو خدمة خلفية. اختر ملفات محلية موثوقة؛ مهلة القراءة تعاونية. أغلق التطبيق تماماً بين الاختبارات.

## المساهمة والترخيص

MIT. وثّق الإصدارات والعتاد وحالة الذاكرة المؤقتة والنتائج القابلة للتكرار؛ لا ندّعي تسريعاً شاملاً.
