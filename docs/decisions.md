# Qarorlar

Reja: "Bek Desktop" ish topshirig'i. Bu yerda uning 11-bo'limidagi savollarning javobi, 3-bo'limdan amalda o'zgargan joylar va yo'l-yo'lakay olingan qarorlar turadi. Nima qayerda sinalgani `docs/testing.md` da.

## 11-bo'limdagi taxminlar

### Kompozitor sozlamalari qayerdan o'qiladi

**Javob:** `cosmic-config` tizim sozlamalarini `XDG_DATA_DIRS` dagi papkalarning `cosmic/<nom>/v<versiya>/<kalit>` yo'lidan, foydalanuvchinikini `HOST_XDG_CONFIG_HOME` (bo'lmasa `XDG_CONFIG_HOME`) dan o'qiydi. Ikkalasini ham faqat bitta jarayonga berish mumkin.

**Qaror:** `/usr/lib/bek-desktop/bek-comp` o'ramasi kompozitor va portalga quyidagilarni beradi, sessiyadagi boshqa dasturlar bu o'zgaruvchilarni ko'rmaydi:

- `XDG_DATA_DIRS=/usr/share/bek-desktop:…`
- `HOST_XDG_CONFIG_HOME=~/.config/bek-desktop/compositor`
- `HOST_XDG_STATE_HOME=~/.local/state/bek-desktop/compositor`

Shu sabab yonida haqiqiy COSMIC o'rnatilgan bo'lsa, ikkalasining sozlamalari aralashmaydi.

**Holati:** manba kodidan aniqlangan (`cosmic-comp` b90ed7e). Yig'ilgan kompozitor bilan hali tekshirilmagan.

Mavzu fayllari formati **v2** (`com.system76.CosmicTheme.{Light,Dark}/v2`), qolganlari v1.

### Portal va `XDG_CURRENT_DESKTOP`

**Qaror:** `XDG_CURRENT_DESKTOP=Bek:GNOME`.

- Chrome, VS Code va boshqa Electron dasturlar parol omborini shu ro'yxatdan tanlaydi. `GNOME` bo'lsa, `gnome-keyring` ishlatiladi.
- Birinchi nom `Bek` bo'lgani uchun `xdg-desktop-portal` `bek-portals.conf` ni oladi: `default=bek;gtk;`, `Secret=gnome-keyring`.
- `gnome-keyring` ning avtomatik ishga tushish yozuvlari ham `OnlyShowIn=GNOME` bilan yozilgan, ular endi ishlaydi. Ubuntu'ning boshqa autostart yozuvlari ko'rib chiqildi: GNOME uchun yozilganlardan faqat keyring va (yoqilgan bo'lsa) Orca ishga tushadi.
- Dasturlar ro'yxati faqat birinchi nomga qaraydi. Aks holda GNOME Sozlamalari ham ko'rinib qolar edi, u esa bu sessiyada ishlamaydi.

**Patch:** portal o'zini D-Bus'da `org.freedesktop.impl.portal.desktop.cosmic` deb ataydi. Shu nomda qolsa, bizning paket haqiqiy COSMIC paketi bilan bitta faylni talashadi. `vendor/patches/xdg-desktop-portal-cosmic/0001-a-name-of-its-own.patch` nomni `….desktop.bek` ga almashtiradi. Patch bitta qator.

**Holati:** patch belgilangan commit'ga toza tushadi. Yig'ilgan portal, Chrome va VS Code bilan tekshirilmagan.

### Oyna ramkalari

**Qaror:** ranglar va radiuslar Bek tokenlaridan yasalgan COSMIC mavzusi orqali beriladi (`vendor/theme` generatori), faol oyna chizig'i aksent rangida. Kompozitorga patch kiritilmadi.

**Holati:** ko'rinishi solishtirilmagan, chunki buning uchun yig'ilgan kompozitor kerak.

### 4K monitorda chizish

**Javob:** sig'adi. O'lchov `cargo run --release -p bek-surface --example frames`, 4 yadroli server protsessorida, videokartasiz, 1000 qatorli ro'yxat:

| Oyna | Scroll kadri (o'rtacha / 95 %) | Butun sahifa qayta chizilsa |
| --- | --- | --- |
| Telefon o'lchami, 100 % | 1,3 / 1,5 ms | 27 ms |
| Full HD | 1,7 / 1,8 ms | 28 ms |
| 2560×1440, 125 % | 2,1 / 2,2 ms | 38 ms |
| 4K, 150 % | 3,0 / 3,2 ms | 42 ms |
| 4K, 200 % | 3,2 / 4,4 ms | 45 ms |

Talab 60 Hz da 16 ms, 120 Hz da 8 ms. Scroll ikkalasiga ham sig'adi, chunki faqat o'zgargan joy chiziladi. Butun sahifa faqat mavzu yoki oyna o'lchami almashganda qayta chiziladi, unda bitta-ikkita kadr tushib qoladi. Subsurface'ga ajratish kerak bo'lmadi.

## Rejadan farq qilgan joylar

| Rejada | Amalda | Sabab |
| --- | --- | --- |
| `cosmic-client-toolkit` | `cosmic-protocols` to'g'ridan-to'g'ri | toolkit eski `smithay-client-toolkit` 0.20 ga bog'langan, bizda 0.21 |
| Ovoz PipeWire orqali | PipeWire'ga `pactl`, `pacat` va GStreamer orqali | `unsafe` bog'lamalarsiz, PipeWire'ning Pulse eshigi yetarli |

## GNOME'ga tegmaslik

- **GSettings:** sessiyada `DCONF_PROFILE=/usr/share/bek-desktop/dconf-profile`. Profil ikki qavat: `user-db:bek` ustida, `user-db:user` ostida. GNOME sozlamalari o'qiladi, yozuv esa `~/.config/dconf/bek` ga tushadi.
- **Standart dasturlar:** `~/.config/bek-mimeapps.list` ga yoziladi, `mimeapps.list` o'zgarmaydi.
- **Sessiya tugaganda** foydalanuvchi systemd'siga qo'shilgan o'zgaruvchilar olib tashlanadi, keyingi GNOME sessiyasi ularni ko'rmaydi.
- **Paket** faqat `/usr` ga yozadi, `postinst` yoki `prerm` skriptlari yo'q.

## Sessiya

- `bek-shell` va `bek-lock` alohida systemd xizmatlari, `Restart=always`. Bittasi yiqilsa, oynalar joyida qoladi.
- Ikkinchi `bek-shell` ishga tushsa, darhol tugaydi, ikkita panel chiqmaydi.
- Parol alohida, darhol tugaydigan jarayonda tekshiriladi. Qulf jarayoni o'ldirilsa, ekran qulflangan qoladi va qulf qayta ochiladi.
- Bek'dan chiqish `systemctl --user stop bek-session.target` orqali.

## Ilovalar

- **Fayllar:** ilova faqat umumiy papkalarni (Rasmlar, Videolar, Musiqa, Hujjatlar, Yuklamalar) ko'radi. Boshqa joydagi fayl ochilsa, nusxasi beriladi.
- **MimeType:** faqat Bek Fayllar ro'yxatdan o'tgan. Rasmlar, Musiqa va Eslatmalar ochiladigan faylni argument sifatida qabul qilmaydi, ularni ro'yxatga qo'yish ishlamaydigan "Bilan ochish" bandini berar edi.
- **Drag-and-drop:** matn ikki tomonga ishlaydi. Tashqaridan tashlangan faylni ilova manifestida `takes = ["files"]` bo'lsagina oladi, hozir bunday ilova faqat Chittak. Ilovadan tashqariga fayl sudrash yo'q, chunki `bek:phone` interfeysida bunday buyruq yo'q.
- **Kamera:** kompyuterda bitta kamera "orqa" kamera hisoblanadi. Videoning ovozi telefondagidek kamera ruxsati bilan yoziladi, mikrofon alohida rad etilgan bo'lsa yozilmaydi.
- **Budilnik:** uxlayotgan kompyuterni uyg'otmaydi.
- **Maxfiy ekran** (skrinshotdan yashirish) taklif qilinmaydi, kompozitorda bunday imkoniyat yo'q.
- **Do'kon:** `https://bek-family.github.io/store`, har bir paket imzosi ochiq kalit bilan tekshiriladi.

## Litsenziya

`cosmic-comp` va portal alohida dastur bo'lib ishga tushadi, `bek-*` crate'lar ularga link qilinmaydi. Ularning belgilangan commit'dagi manbasi va patch'lar `.deb` ichida, `/usr/share/doc/bek-desktop/sources` da. Mavzu generatori (`vendor/theme`, MPL) paketga kirmaydi, faqat uning natijasi kiradi.
