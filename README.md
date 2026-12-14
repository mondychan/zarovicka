# zarovicka

Česká evidence práce pro jednoho kontraktora. Vyberte odběratele a kliknutím na žárovku začněte měřit. Druhým kliknutím práci ukončíte. Pro různé odběratele může měření běžet současně. Zavření webu ani restart služby čas nezastaví.

![Měření na desktopu](frontend/screenshots/desktop.png)

[Ukázka mobilního rozhraní](frontend/screenshots/mobile.png) · [Nasazení a zálohy](docs/deployment.md) · [API](docs/api.md) · [Bezpečnost](docs/security.md) · [Architektura](docs/architecture.md)

## Spuštění přes Docker Compose

Potřebujete Docker s Compose v2 na Linuxu AMD64 nebo ARM64, případně Docker Desktop. Příkazy spouštějte v adresáři s [compose.yaml](compose.yaml).

```sh
git clone https://github.com/mondychan/zarovicka.git
cd zarovicka
docker compose pull
docker compose up -d
docker compose ps
docker compose exec zarovicka zarovicka setup-token
```

Pro vlastní sestavení místo stažení vydaného obrazu použijte následující příkazy. V PowerShellu nahraďte první řádek příkazem `$env:ZAROVICKA_IMAGE="zarovicka:local"`.

```sh
export ZAROVICKA_IMAGE=zarovicka:local
docker build -t zarovicka:local .
docker compose up -d
docker compose exec zarovicka zarovicka setup-token
```

Otevřete [localhost:8080](http://localhost:8080) v aktuálním Chromiu. Pro mobil a vzdálený přístup nastavte [HTTPS proxy](docs/deployment.md). Kód z terminálu vložte do průvodce. Nové spuštění příkazu nahradí dřívější kód, po inicializaci už kód nelze vydat. Zadejte vlastní údaje, časové pásmo a případně prvního odběratele.

**Hlavní heslo nelze změnit ani obnovit.** Uložte je ve správci hesel. Webová relace se po 30 minutách nečinnosti zamkne. Každý vydaný API klíč může pracovat i po restartu a bez přihlášeného webu. Zrušte nepotřebné klíče v Nastavení. Obnova ze zálohy vyžaduje hlavní heslo a zneplatní všechny původní API klíče.

## Účtování

- Čas se eviduje na sekundy. Každý úkol se zaokrouhlí nahoru na celé minuty. Dva zásahy po 30 sekundách znamenají dvě účtované minuty.
- Přelom měsíce rozdělí úkol ve výkazech o místní půlnoci. Obě části se účtují jednotlivě. Přechod na letní čas nemění skutečné trvání.
- Sazby zadávejte v Kč za hodinu včetně DPH. Každý řádek se zaokrouhlí na haléře. Pozdější změna sazby neovlivní starší záznamy.
- V Historii lze doplnit práci, upravit časy či poznámky a stornovat omyl. Předchozí hodnoty zůstávají uložené. Odběratele lze archivovat a obnovit.
- Výkazy vytvoří měsíční podklad k fakturaci pro vybraného odběratele v PDF nebo CSV. Vypnutím cen skryjete částky i sazby. Stažené dokumenty jsou čitelné. Uchovávejte je bezpečně.

## Vývoj a testy

Pro Linux použijte aktuální stabilní Rust, Node.js 24, Python 3, kompilátor C, pkg-config, libssl-dev a fonts-dejavu-core. Nejdříve sestavte web. Rust načítá jeho výstup z adresáře `frontend/dist`.

```sh
npm --prefix frontend ci
npm --prefix frontend test
npm --prefix frontend run build
export OPENSSL_NO_VENDOR=1
cargo test --locked --manifest-path backend/Cargo.toml
cargo build --locked --manifest-path backend/Cargo.toml
(cd frontend && npx playwright install chromium && npm run test:e2e)
docker build -t zarovicka:test .
python3 tests/deployment/smoke.py zarovicka:test
```

| Část | Účel |
|---|---|
| backend/src | Server Axum, přihlášení, SQLCipher, výpočty, exporty, CLI |
| backend/migrations | SQL pro založení databáze a evidenci přístupů |
| frontend/src | České uživatelské rozhraní v TypeScriptu |
| frontend/tests | Testy výpočtů rozhraní a prohlížeče |
| tests/deployment | Ověření skutečného Docker obrazu |
| .github/workflows | Kontroly a publikace obrazů do GitHub Container Registry |
| docs | Provoz, popis API, zabezpečení a vývoj |

[Licence MIT](LICENSE) · [Změny](CHANGELOG.md) · [Hlášení bezpečnostních problémů](SECURITY.md)
