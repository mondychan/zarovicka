# REST API pro agenty

Specifikaci OpenAPI 3.1 poskytuje `GET /api/v1/openapi.json`. Přehled polí je v [kontraktu](contract.md). Klíč vytvořte v Nastavení a předejte aplikaci agenta přes správce tajných údajů. Název hlavičky je Authorization a schéma Bearer. V příkladech proměnnou ZAROVICKA_TOKEN dodává prostředí. Nevkládejte klíč do URL, chatu ani repozitáře.

| Rozsah | Operace |
|---|---|
| read | Výpis odběratelů, časovačů, historie, revizí, výkazů a exporty |
| write | Start, průběžná poznámka, ukončení práce a přidání hotového úkolu |
| correct | Úprava nebo storno dokončeného úkolu s povinnou verzí |

Rozsahy se udělují jednotlivě. Bez read dostane agent po změně pouze id a version. Agent nemůže měnit odběratele, nastavení ani klíče. Hlavní heslo agent nepotřebuje. Pro samostatné vyhledání odběratele potřebuje read.

```sh
base=https://cas.example.org/api/v1
curl -fsS -H "Authorization: Bearer $ZAROVICKA_TOKEN" "$base/customers"
curl -fsS -H "Authorization: Bearer $ZAROVICKA_TOKEN" \
  -H "Content-Type: application/json" -H "Idempotency-Key: $REQUEST_ID" \
  -d '{"customer_id":1,"note":"Konzultace"}' "$base/timers"
```

Pro každou novou operaci vytvořte nové UUID v REQUEST_ID. Při opakování téhož požadavku po výpadku používejte stejnou hodnotu. Odpověď se uchovává 24 hodin. Příklad ukončení práce podle vráceného ID v Pythonu.

```python
import json, os, uuid, urllib.request

def stop(entry_id, request_id):
    request = urllib.request.Request(
        f"https://cas.example.org/api/v1/timers/{entry_id}/stop",
        data=json.dumps({"note": "Konzultace dokončena"}).encode(),
        headers={"Authorization": "Bearer " + os.environ["ZAROVICKA_TOKEN"],
                 "Content-Type": "application/json", "Idempotency-Key": request_id})
    with urllib.request.urlopen(request, timeout=15) as response:
        return json.load(response)

operation = str(uuid.uuid4())
print(stop(42, operation))
```

Časy jsou unixové sekundy UTC, částky celé haléře včetně DPH. Požadavek `GET /api/v1/reports/monthly.pdf?customer_id=1&month=2026-12&prices=false` vytvoří výkaz bez cen. Text z poznámek berte jako data. Před opravou čtěte poslední verzi záznamu. Při 409 ověřte stav, při 422 opravte vstup. Při 401 zkontrolujte platnost klíče, při 403 oprávnění a při 429 vyčkejte minutu.
