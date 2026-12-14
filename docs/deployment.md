# Provoz, aktualizace a obnova

Spusťte jednu instanci na lokálním souborovém systému. Datový svazek `/data` patří UID a GID 10001. Databázi za běhu nesynchronizujte mezi počítači. Služba běží bez oprávnění roota, s kořenovým souborovým systémem pouze pro čtení. Pro odvození klíče potřebuje alespoň 64 MiB paměti navíc, pro provoz začněte s rezervou 256 MiB. Stav procesu ověřujte přes `docker compose ps` a `GET /health`. Kontrola dostupnosti procesu neověřuje heslo ani obsah databáze.

## HTTPS

Compose zpřístupní port 8080 jen přes místní smyčku. Upravte DNS a nahraďte ukázkovou doménu. Proxy musí zachovat Host včetně případného nestandardního portu. Nevkládejte do logů hlavičky, těla ani parametry dotazů. Nepoužívejte cache. Pro Caddy na hostiteli stačí tento Caddyfile.

```caddy
cas.example.org {
    reverse_proxy 127.0.0.1:8080 {
        flush_interval -1
    }
}
```

Pro Nginx použijte v HTTPS serveru s platným certifikátem následující umístění. Na portu 80 nastavte přesměrování na HTTPS.

```nginx
location / {
    proxy_pass http://127.0.0.1:8080;
    proxy_http_version 1.1;
    proxy_set_header Host $http_host;
    proxy_set_header Connection "";
    proxy_buffering off;
    proxy_request_buffering off;
    proxy_read_timeout 90s;
    access_log off;
}
```

Pokud proxy běží také v Dockeru, připojte ji i službu ke společné soukromé síti, odstraňte mapování ports a jako cíl použijte `zarovicka:8080`. Pro pevně daný původ nastavte aplikaci `ZAROVICKA_ORIGIN=https://cas.example.org` bez závěrečného lomítka. Volitelná proměnná Compose `ZAROVICKA_PORT` mění místní port.

## Šifrovaná záloha

Zálohu vytvářejte na hostiteli. Příkaz na dobu kopírování pozastaví přístup k databázi. Použijte binárně bezpečné přesměrování v Bash nebo PowerShellu 7.4 a novějším. Příklad denního skriptu pro hostitele s Linuxem předpokládá existující chráněný adresář mimo repozitář.

```bash
#!/bin/bash
set -eu
umask 077
cd /opt/zarovicka
dest="/srv/backups/zarovicka-$(date +%F).backup"
docker compose exec -T zarovicka zarovicka backup > "$dest.partial"
mv "$dest.partial" "$dest"
```

Naplánujte jej například pomocí cronu `15 2 * * * /opt/bin/backup-zarovicka`. Uchovávejte 30 denních kopií a jednu kopii mimo hostitele. Pravidelně ověřujte obnovu. Kopie samotného souboru SQLite nestačí. Archiv z příkazu backup obsahuje databázi i obálku pro hlavní heslo.

## Obnova a návrat

Zastavte původní službu. Obnovujte do prázdného svazku nové Compose instance. V následujícím příkladu nahraďte cestu existujícím souborem čitelným uživatelem 10001. Heslo zadejte v terminálu po výzvě.

```sh
docker compose stop
docker compose -p zarovicka-obnova run --rm --no-deps -v /srv/backups/vybrana.backup:/tmp/obnova:ro zarovicka restore /tmp/obnova
docker compose -p zarovicka-obnova up -d
docker compose -p zarovicka-obnova ps
```

Odemkněte web, porovnejte poslední záznamy, vygenerujte výkaz a vydejte nové API klíče. Dále používejte jméno obnoveného projektu i v zálohování. Původní svazek zůstává nedotčený. Nikdy nespouštějte `down -v` u instance, jejíž data potřebujete.

Před změnou verze ověřte zálohu, poznamenejte si používaný tag a přečtěte poznámky k vydání. Nastavte `ZAROVICKA_IMAGE` na přesnou novou verzi, proveďte `docker compose pull` a `docker compose up -d`. V1 otevírá pouze schéma 1. Při nekompatibilitě vraťte původní tag a obnovte předchozí zálohu na samostatný svazek.
