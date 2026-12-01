
import { getCurrentLanguage } from './i18n';

const strings = {
  'pt-BR': {
    search: 'Pesquisar opções...',
    empty: 'Nenhuma opção encontrada',
    select: 'Selecione uma opção',
  },
  'en-US': {
    search: 'Search options...',
    empty: 'No options found',
    select: 'Select an option',
  },
  'es-ES': {
    search: 'Buscar opciones...',
    empty: 'No se encontraron opciones',
    select: 'Selecciona una opción',
  },
};

const components = new Map<
  HTMLSelectElement,
  CustomSelect
>();

let activeSelect: CustomSelect | null = null;
let sequence = 0;

function translations() {
  return strings[getCurrentLanguage()] ?? strings['pt-BR'];
}

class CustomSelect {
  select: HTMLSelectElement;
  wrapper: HTMLDivElement;
  trigger: HTMLButtonElement;
  label: HTMLSpanElement;
  menu: HTMLDivElement;
  search: HTMLInputElement;
  list: HTMLDivElement;

  opened = false;
  highlighted = -1;
  options: HTMLOptionElement[] = [];
  lastState = '';

  constructor(select: HTMLSelectElement) {
    this.select = select;

    const id = `cobble-select-${++sequence}`;

    this.wrapper = document.createElement('div');
    this.wrapper.className = 'cobble-select';

    this.trigger = document.createElement('button');
    this.trigger.type = 'button';
    this.trigger.className = 'cobble-select-trigger';
    this.trigger.setAttribute('role', 'combobox');
    this.trigger.setAttribute('aria-haspopup', 'listbox');
    this.trigger.setAttribute('aria-expanded', 'false');
    this.trigger.setAttribute('aria-controls', `${id}-list`);

    const accessibleLabel =
      select.labels?.[0]?.textContent?.trim() ||
      select.getAttribute('aria-label');

    if (accessibleLabel) {
      this.trigger.setAttribute('aria-label', accessibleLabel);
    }

    this.label = document.createElement('span');
    this.label.className = 'cobble-select-label';

    const arrow = document.createElement('span');
    arrow.className = 'cobble-select-arrow';
    arrow.setAttribute('aria-hidden', 'true');

    arrow.innerHTML = `
      <svg width="16" height="16" viewBox="0 0 24 24"
        fill="none" stroke="currentColor"
        stroke-width="2" stroke-linecap="round"
        stroke-linejoin="round">
        <path d="m6 9 6 6 6-6"/>
      </svg>
    `;

    this.trigger.append(this.label, arrow);

    this.menu = document.createElement('div');
    this.menu.className = 'cobble-select-menu';
    this.menu.hidden = true;

    this.search = document.createElement('input');
    this.search.type = 'search';
    this.search.className = 'cobble-select-search';
    this.search.autocomplete = 'off';

    this.list = document.createElement('div');
    this.list.className = 'cobble-select-options';
    this.list.id = `${id}-list`;
    this.list.setAttribute('role', 'listbox');

    this.menu.append(this.search, this.list);
    this.wrapper.append(this.trigger);

    select.insertAdjacentElement('afterend', this.wrapper);
    document.body.append(this.menu);

    select.classList.add('cobble-native-select');
    select.tabIndex = -1;

    this.trigger.addEventListener('click', () => {
      this.opened ? this.close() : this.open();
    });

    this.trigger.addEventListener('keydown', event => {
      this.handleKeyboard(event);
    });

    this.search.addEventListener('keydown', event => {
      this.handleKeyboard(event);
    });

    this.search.addEventListener('input', () => {
      this.highlighted = -1;
      this.renderOptions();
      this.moveHighlight(1);
    });

    select.addEventListener('change', () => {
      this.sync();
    });

    select.addEventListener('invalid', event => {
      event.preventDefault();
      this.trigger.focus();
      this.open();
    });

    select.addEventListener('focus', () => {
      this.trigger.focus();
    });

    this.sync();
  }

  sync() {
    const t = translations();

    const selected =
      this.select.options[this.select.selectedIndex];

    this.label.textContent =
      selected?.textContent || t.select;

    this.trigger.disabled = this.select.disabled;

    this.trigger.setAttribute(
      'aria-required',
      String(this.select.required)
    );

    this.wrapper.hidden = this.select.hidden;

    const accessibleLabel =
      this.select.labels?.[0]?.textContent?.trim() ||
      this.select.getAttribute('aria-label') ||
      t.select;

    this.trigger.setAttribute(
      'aria-label',
      accessibleLabel
    );

    this.search.placeholder = t.search;
    this.search.setAttribute('aria-label', t.search);

    const state = JSON.stringify([
      this.select.selectedIndex,
      this.select.disabled,
      getCurrentLanguage(),
      Array.from(this.select.options).map(option => [
        option.value,
        option.textContent,
        option.disabled,
        option.hidden,
      ]),
    ]);

    if (state !== this.lastState) {
      this.lastState = state;

      if (this.opened) {
        this.renderOptions();
      }
    }

    if (
      this.opened &&
      (
        this.select.disabled ||
        this.trigger.getClientRects().length === 0
      )
    ) {
      this.close(false);
    }
  }

  open() {
    if (this.select.disabled) return;

    activeSelect?.close(false);

    activeSelect = this;
    this.opened = true;

    this.search.value = '';
    this.search.hidden =
      this.select.options.length <= 10;

    this.menu.hidden = false;
    this.wrapper.classList.add('is-open');

    this.trigger.setAttribute('aria-expanded', 'true');

    this.renderOptions();

    this.highlighted = this.options.findIndex(
      option => option.selected
    );

    this.updateHighlight();
    this.position();

    if (!this.search.hidden) {
      this.search.focus();
    } else {
      this.trigger.focus();
    }
  }

  close(focus = true) {
    this.opened = false;
    this.menu.hidden = true;

    this.wrapper.classList.remove('is-open');

    this.trigger.setAttribute('aria-expanded', 'false');
    this.trigger.removeAttribute('aria-activedescendant');

    if (activeSelect === this) {
      activeSelect = null;
    }

    if (focus) {
      this.trigger.focus();
    }
  }

  position() {
    if (!this.opened) return;

    const rect = this.trigger.getBoundingClientRect();

    const below = window.innerHeight - rect.bottom - 16;
    const above = rect.top - 16;

    const openUp = below < 240 && above > below;

    const available = Math.max(
      0,
      openUp ? above : below
    );

    this.menu.style.width =
      `${Math.min(rect.width, window.innerWidth - 16)}px`;

    this.menu.style.left =
      `${Math.max(8, rect.left)}px`;

    this.menu.style.maxHeight =
      `${Math.min(340, available)}px`;

    this.menu.style.top = openUp
      ? 'auto'
      : `${rect.bottom + 6}px`;

    this.menu.style.bottom = openUp
      ? `${window.innerHeight - rect.top + 6}px`
      : 'auto';
  }

  renderOptions() {
    const query = this.search.value
      .trim()
      .toLocaleLowerCase();

    this.options = Array.from(
      this.select.options
    ).filter(option =>
      !option.hidden &&
      (option.textContent ?? '')
        .toLocaleLowerCase()
        .includes(query)
    );

    this.list.replaceChildren();

    if (this.options.length === 0) {
      const empty = document.createElement('p');

      empty.className = 'cobble-select-empty';
      empty.textContent = translations().empty;

      this.list.append(empty);
      return;
    }

    this.options.forEach((option, index) => {
      const row = document.createElement('div');

      row.className = 'cobble-select-option';
      row.id = `${this.list.id}-${index}`;

      row.setAttribute('role', 'option');
      row.setAttribute(
        'aria-selected',
        String(option.selected)
      );

      row.setAttribute(
        'aria-disabled',
        String(this.isDisabled(option))
      );

      const text = document.createElement('span');
      text.textContent = option.textContent;

      row.append(text);

      if (option.selected) {
        row.classList.add('is-selected');

        const check = document.createElement('span');
        check.className = 'cobble-select-check';
        check.textContent = '✓';
        row.append(check);
      }

      if (this.isDisabled(option)) {
        row.classList.add('is-disabled');
      }

      row.addEventListener('click', () => {
        this.choose(option);
      });

      this.list.append(row);
    });
  }

  isDisabled(option: HTMLOptionElement) {
    return option.disabled ||
      (
        option.parentElement instanceof HTMLOptGroupElement &&
        option.parentElement.disabled
      );
  }

  choose(option: HTMLOptionElement) {
    if (
      this.select.disabled ||
      this.isDisabled(option)
    ) return;

    const previous = this.select.selectedIndex;

    this.select.selectedIndex = option.index;

    this.close();
    this.sync();

    if (previous !== option.index) {
      this.select.dispatchEvent(
        new Event('input', { bubbles: true })
      );

      this.select.dispatchEvent(
        new Event('change', { bubbles: true })
      );
    }
  }

  moveHighlight(direction: number) {
    const count = this.options.length;

    if (!count) return;

    let index = this.highlighted;

    for (let attempt = 0; attempt < count; attempt++) {
      index = (index + direction + count) % count;

      if (!this.isDisabled(this.options[index])) {
        this.highlighted = index;
        this.updateHighlight();
        return;
      }
    }
  }

  updateHighlight() {
    this.list.querySelectorAll(
      '.cobble-select-option'
    ).forEach((row, index) => {
      row.classList.toggle(
        'is-highlighted',
        index === this.highlighted
      );
    });

    const current =
      this.list.children[this.highlighted];

    if (current instanceof HTMLElement) {
      this.trigger.setAttribute(
        'aria-activedescendant',
        current.id
      );

      current.scrollIntoView({
        block: 'nearest',
      });
    }
  }

  handleKeyboard(event: KeyboardEvent) {
    switch (event.key) {
      case 'ArrowDown':
      case 'ArrowUp':
        event.preventDefault();

        if (!this.opened) {
          this.open();
        } else {
          this.moveHighlight(
            event.key === 'ArrowDown' ? 1 : -1
          );
        }
        break;

      case 'Enter':
        event.preventDefault();

        if (!this.opened) {
          this.open();
        } else {
          const option =
            this.options[this.highlighted];

          if (option) this.choose(option);
        }
        break;

      case 'Escape':
        if (this.opened) {
          event.preventDefault();
          event.stopPropagation();
          this.close();
        }
        break;

      case 'Tab':
        this.close(false);
        break;
    }
  }

  destroy() {
    this.close(false);
    this.wrapper.remove();
    this.menu.remove();
  }
}

let installed = false;

export function installCustomSelects() {
  if (installed) return;
  installed = true;

  function scan() {
    for (const [select, component] of components) {
      if (!select.isConnected) {
        component.destroy();
        components.delete(select);
      } else {
        component.sync();
      }
    }

    document.querySelectorAll<HTMLSelectElement>(
      'select:not([multiple])'
    ).forEach(select => {
      if (!components.has(select) && select.size <= 1) {
        components.set(
          select,
          new CustomSelect(select)
        );
      }
    });
  }

  let scheduled = false;

  function scheduleScan() {
    if (scheduled) return;

    scheduled = true;

    requestAnimationFrame(() => {
      scheduled = false;
      scan();
    });
  }

  const observer = new MutationObserver(records => {
    const relevant = records.some(record => {
      const target = record.target;

      const element = target instanceof Element
        ? target
        : target.parentElement;

      return !element?.closest(
        '.cobble-select, .cobble-select-menu'
      );
    });

    if (relevant) scheduleScan();
  });

  observer.observe(document.body, {
    childList: true,
    subtree: true,
    characterData: true,
    attributes: true,
    attributeFilter: [
      'disabled', 'selected', 'hidden', 'value', 'class'
    ],
  });

  document.addEventListener('pointerdown', event => {
    if (!activeSelect) return;

    const target = event.target as Node;

    if (
      !activeSelect.wrapper.contains(target) &&
      !activeSelect.menu.contains(target)
    ) {
      activeSelect.close(false);
    }
  });

  document.addEventListener('click', event => {
    if (!(event.target instanceof Element)) return;

    const label = event.target.closest('label');

    if (label?.control instanceof HTMLSelectElement) {
      const component = components.get(label.control);

      if (component) {
        event.preventDefault();
        component.trigger.focus();
      }
    }
  });

  window.addEventListener('resize', () => {
    activeSelect?.position();
  });

  window.addEventListener('scroll', () => {
    activeSelect?.position();
  }, true);

  // Synchronize programmatic changes to select.value.
  window.setInterval(scan, 500);

  scan();
}