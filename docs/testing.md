# Sinov hisoboti

Uch holat ishlatiladi: **sinaldi** (qayerda), **sinalmadi** (nega), **ishlamaydi**.

## Sinov joylari

- **Nested:** Ubuntu 26.04 chroot, `sway` ekransiz va dasturiy chizish bilan. Bek dasturlari haqiqiy, kompozitor boshqa. Avtomatik qismi `cargo xtask test`: 29 ta rasm golden bilan solishtiriladi.
- **VM:** QEMU, KVM'siz, toza Ubuntu 26.04, haqiqiy systemd va logind. Paket haqiqiy, lekin `cosmic-comp` o'rnida `sway`, portal o'rnida bo'sh dastur turgan. GNOME va GDM yo'q.
- `cosmic-comp` va portal shu paytgacha **yig'ilmagan**. Shu sabab ular bilan bog'liq hech narsa sinalmagan va topshiriladigan yakuniy `.deb` hali yo'q.

## Qabul mezonlari

| Mezon | Holat |
| --- | --- |
| `.deb` toza tizimga o'rnatiladi | Sinaldi (chroot va VM, o'rinbosar kompozitor bilan). Tizim fayllari o'zgarmadi |
| O'chirilgach bizning fayl qolmaydi, uy papkasi joyida | Sinaldi (chroot, `purge` dan oldin va keyin hamma fayl solishtirildi) |
| Bek sessiyasiga kirish va chiqish | Sinaldi (VM, `sway` bilan). Chiqishda jarayon ham, bizning o'zgaruvchi ham qolmadi, qayta kirish ishladi |
| Chiqib GNOME'ga kirish | Sinalmadi: VM'da GNOME yo'q edi |
| Bek ilovalar | Qisman sinaldi (nested), pastdagi jadvalda |
| 8-bo'limdagi native ilovalar | Sinalmadi: `cosmic-comp` kerak |
| Matn clipboard va drag-and-drop bilan ikki tomonga | Sinaldi (nested, GTK 4 dasturi va `wl-clipboard` bilan) |
| Rasm va fayl drag-and-drop | Ichkariga: sinalmadi, faylni faqat Chittak oladi, u hisob so'raydi. Tashqariga: **ishlamaydi**, ilova interfeysida bunday buyruq yo'q |
| `bek-shell` o'ldirilsa, oynalar joyida | Sinaldi (nested va VM) |
| `bek-lock` o'ldirilsa, ekran qulf qoladi | Sinaldi (nested va VM), kuzatuvchi ham qayta ishga tushirilgan holatda |
| Ikki monitor, 100/125/150 % | Sinaldi (nested): panel, launcher, qulf har monitorda, matn tiniq. Qulflangan paytda monitor uzildi, qulf joyida qoldi |
| 200 % | Chizish tezligi o'lchandi, oynada ko'rilmadi |
| Tinch holatda CPU < 1 % | Sinaldi (nested, release): 15 soniyada `bek-shell` 0, `bek-lock` 0, Eslatmalar 20 ms (0,1 %), Sozlamalar 0 |
| Scroll kadri 16 ms / 8 ms | Sinaldi (release): 4K'da 3,2 ms, 95 % kadr 4,4 ms ichida |
| Ilova keshdan 300 ms ichida | Sinaldi (nested, release): buyruqdan birinchi sahifagacha 31–68 ms |
| `oʻ`, `gʻ` kiritish | Sinaldi (nested, virtual klaviatura bilan) |
| uz, ru, en layout'larini almashtirish | Sinalmadi: COSMIC protokoli kerak |
| Interfeys uch tilda | Sinaldi (nested, goldenlar) |
| `cargo xtask check`, `cargo deny check` | Toza. `bek-sdk` ning `desktop` branch'ida `cargo xtask check` ham toza |
| `bek-os` goldenlari | Sinalmadi (QEMU'dagi goldenlar). 11 ta ilovaning rasmlari eski va yangi SDK bilan bir xil chiqdi |

## Qismlar bo'yicha

| Qism | Sinaldi | Sinalmadi |
| --- | --- | --- |
| `bek-run` | klaviatura, tahrir, clipboard, sichqoncha, kesh, bitta nusxa, yiqilgan va osilib qolgan ilova, "Qayta ochish", `--wake`, ekran o'quvchi (AT-SPI daraxti) | IME, Orca'ning o'zi |
| Ovoz va kamera | musiqa (ovoz chiqdi, MPRIS bor), video, mikrofon, kamera ko'rinishi, surat, ovozli video. Kamera soxta PipeWire manbasi edi | haqiqiy veb-kamera, qo'ng'iroq (`rtc`) |
| `bek-shell` | panel, launcher, bildirishnoma, markaz, tray menyulari, tezkor sozlamalar, OSD, budilnik, ulashish, skrinshot (ekran va joy). NetworkManager, BlueZ, UPower soxta xizmat edi | workspace, oynani yig'ish va oldinga chiqarish, faol oyna skrinshoti |
| Polkit | noto'g'ri parol rad etildi | to'g'ri parol bilan `pkexec` |
| `bek-settings` | 13 sahifa, mavzu va aksent darhol almashadi, 15 soniyada qaytish, do'kondan o'rnatish va ochish | kompozitor sozlamalarining haqiqatan qo'llanishi, asosiy monitor, do'kondan yangilash |
| `bek-lock` | noto'g'ri va to'g'ri parol, 1 daqiqa bo'sh turganda qulf, 20 soniyadan keyin ekran o'chishi, logind buyrug'i, uyqu signali | haqiqiy uyqu, qopqoq, video paytida qulflanmaslik |
| Bek Fayllar | tashqaridan berilgan rasm, matn, qo'shiq va boshqa papkadagi fayl ochildi | |
| Ilovalar | Eslatmalar, Kamera, Musiqa, Rasmlar, Soat, Fayllar ochildi va asosiy ishi ko'rildi. Kalkulyator va Chittak faqat ochildi | Taqvim, Kontaktlar, Vazifalar qo'lda ko'rilmadi |

## Ma'lum kuzatuv

Kamerada olingan ilk videolardan ikkitasi bo'sh chiqdi (615 bayt), keyingi 20 dan ortig'i butun. Sababi aniqlanmadi. Hozir rasmsiz video saqlanmaydi va log'ga yoziladi.

## Kompozitor yig'ilgach qilinadigan ish

1. `cargo xtask comp`, keyin `cargo xtask deb`: yakuniy paket.
2. `cargo xtask nested`: ramka rangi, layout, workspace, oynalar ro'yxati, sozlamalar papkasi.
3. Portal: fayl tanlash, skrinshot, ekran ulashish, `color-scheme`.
4. `cargo xtask vm`: GNOME bilan birga, 8-bo'limdagi ilovalar. Bu vazifaning o'zi ham hali ishga tushirilmagan.

## Sizning kompyuteringizda tekshiriladigan ro'yxat

- [ ] O'rnatish, GDM'da "Bek" ni tanlash, kirish, chiqish, keyin GNOME'ga kirish: GNOME mavzusi va sozlamalari avvalgidek.
- [ ] NVIDIA: miltillash yo'q, tashqi monitor ishlaydi, video silliq.
- [ ] 120/144 Hz: Sozlamalar → Ekranlar'da chastota tanlanadi, scroll silliq.
- [ ] Monitorni uzib-ulash, noutbuk qopqog'ini yopish.
- [ ] Uyqu va uyg'onish: uyg'onganda birinchi bo'lib qulf ko'rinadi.
- [ ] Bluetooth quloqchin: ulash, ovoz chiqishini tanlash.
- [ ] Wi-Fi: parolli va korporativ tarmoq.
- [ ] Veb-kamera va mikrofon: Bek Kamera, Chittak qo'ng'irog'i.
- [ ] Firefox va Chrome: video, fayl yuklash, Google Meet'da ekran ulashish. Chrome parolni saqlaydi.
- [ ] VS Code: 125 % da tiniqlik, GitHub login qayta ishga tushgandan keyin saqlanadi.
- [ ] Karvon Studio, JetBrains IDE: menyular joyida, layout almashadi.
- [ ] Telegram: tray, clipboard'dan rasm, qo'ng'iroq.
- [ ] LibreOffice: fayl dialogi, chop etish. OBS: ekran va oyna yozish.
- [ ] Steam va bitta 3D o'yin: to'liq ekran, sichqoncha tutilishi. Video va o'yin paytida ekran qulflanmaydi.
- [ ] `sudo apt purge bek-desktop` dan keyin GNOME avvalgidek ishlaydi.
