(() => {
  'use strict';

  const header = document.querySelector('[data-header]');
  if (header) {
    const onScroll = () => header.classList.toggle('is-scrolled', window.scrollY > 8);
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
  }

  const burger = document.querySelector('[data-burger]');
  const nav = document.querySelector('[data-nav]');
  if (burger && nav) {
    const close = () => {
      nav.classList.remove('is-open');
      burger.classList.remove('is-open');
      burger.setAttribute('aria-expanded', 'false');
    };

    burger.addEventListener('click', () => {
      const open = nav.classList.toggle('is-open');
      burger.classList.toggle('is-open', open);
      burger.setAttribute('aria-expanded', String(open));
    });

    nav.addEventListener('click', (event) => {
      if (event.target.closest('a')) close();
    });
  }

  document.querySelectorAll('[data-uppercase]').forEach((input) => {
    input.addEventListener('input', () => {
      input.value = input.value.toUpperCase();
    });
  });

  const copyText = async (text) => {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return;
    }
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.append(area);
    area.select();
    document.execCommand('copy');
    area.remove();
  };

  document.querySelectorAll('[data-copy]').forEach((button) => {
    button.addEventListener('click', async () => {
      const box = button.closest('[data-copy-box]');
      const source = box && box.querySelector('[data-copy-source]');
      if (!source) return;

      const label = button.textContent;
      try {
        await copyText(source.textContent.trim());
        button.textContent = 'Скопировано';
      } catch {
        button.textContent = 'Не получилось';
      }
      setTimeout(() => {
        button.textContent = label;
      }, 1600);
    });
  });

  const money = (value) => `${value.toLocaleString('ru-RU')} ₽`;

  const checkout = document.querySelector('[data-checkout]');
  if (checkout) {
    const input = checkout.querySelector('[data-promo-input]');
    const check = checkout.querySelector('[data-promo-check]');
    const status = checkout.querySelector('[data-promo-status]');
    const discountRow = document.querySelector('[data-discount-row]');
    const discount = document.querySelector('[data-discount]');
    const total = document.querySelector('[data-total]');
    const price = Number(checkout.dataset.price) || 0;

    const setStatus = (message, kind) => {
      status.textContent = message;
      status.className = kind ? `field-hint ${kind}` : 'field-hint';
    };

    const reset = (message) => {
      discountRow.hidden = true;
      total.textContent = money(price);
      setStatus(message, 'is-error');
    };

    const apply = async () => {
      const code = input.value.trim();
      if (!code) {
        reset('Введите промокод');
        return;
      }

      check.disabled = true;
      try {
        const response = await fetch(
          `/api/v1/promo?code=${encodeURIComponent(code)}&price=${price}`,
          { headers: { Accept: 'application/json' } },
        );
        const data = await response.json();
        if (data.valid) {
          discountRow.hidden = false;
          discount.textContent = `−${money(data.discount_rub)}`;
          total.textContent = money(data.total_rub);
          setStatus(data.message, 'is-ok');
        } else {
          reset(data.message);
        }
      } catch {
        reset('Не удалось проверить промокод');
      } finally {
        check.disabled = false;
      }
    };

    check.addEventListener('click', apply);
    input.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') {
        event.preventDefault();
        apply();
      }
    });
  }

  const probe = document.querySelector('[data-probe]');
  if (probe) {
    const button = probe.querySelector('[data-probe-run]');
    const summary = probe.querySelector('[data-probe-summary]');
    const rows = Array.from(probe.querySelectorAll('[data-url]'));

    const setState = (cell, kind, text) => {
      const state = cell.querySelector('.probe-state');
      state.className = `probe-state ${kind}`;
      state.textContent = text;
    };

    const attemptDirect = async (url) => {
      const started = performance.now();
      const controller = new AbortController();
      const timer = setTimeout(() => controller.abort(), 6000);
      try {
        await fetch(url, {
          mode: 'no-cors',
          cache: 'no-store',
          signal: controller.signal,
        });
        return { ok: true, ms: Math.max(1, Math.round(performance.now() - started)) };
      } catch {
        return { ok: false, ms: null };
      } finally {
        clearTimeout(timer);
      }
    };

    const checkDirect = async (url) => {
      const first = await attemptDirect(url);
      if (first.ok) return first;
      await new Promise((resolve) => setTimeout(resolve, 400));
      return attemptDirect(url);
    };

    button.addEventListener('click', async () => {
      const label = button.textContent;
      button.disabled = true;
      button.textContent = 'Проверяем…';
      rows.forEach((row) => {
        setState(row.querySelector('.probe-cell--direct'), 'is-wait', 'проверка…');
        setState(row.querySelector('.probe-cell--gateway'), 'is-wait', 'проверка…');
      });

      const gateway = fetch(probe.dataset.probeUrl, { headers: { Accept: 'application/json' } })
        .then((response) => (response.ok ? response.json() : null))
        .catch(() => null);
      const direct = Promise.all(rows.map((row) => checkDirect(row.dataset.url)));

      const [gatewayData, directResults] = await Promise.all([gateway, direct]);
      const byHost = new Map(
        (gatewayData && gatewayData.results ? gatewayData.results : []).map((result) => [result.host, result]),
      );

      let directOk = 0;
      let gatewayOk = 0;

      rows.forEach((row, index) => {
        const result = directResults[index];
        const gatewayCell = row.querySelector('.probe-cell--gateway');
        const viaGateway = byHost.get(row.dataset.host);

        if (result.ok) directOk += 1;
        setState(
          row.querySelector('.probe-cell--direct'),
          result.ok ? 'is-ok' : 'is-bad',
          result.ok ? `${result.ms} мс` : 'нет ответа',
        );

        if (!viaGateway) {
          setState(gatewayCell, 'is-bad', 'неизвестно');
        } else if (viaGateway.ok) {
          gatewayOk += 1;
          setState(gatewayCell, 'is-ok', `${viaGateway.ms} мс`);
        } else {
          setState(gatewayCell, 'is-bad', viaGateway.error || 'нет ответа');
        }
      });

      summary.textContent =
        `Напрямую доступно ${directOk} из ${rows.length}. ` +
        `Через шлюз ЛУЧ — ${gatewayOk} из ${rows.length}. ` +
        'Задержка шлюза измерена с сервера, ваша может отличаться.';

      button.disabled = false;
      button.textContent = label;
    });
  }
})();
