import { getCurrentLanguage } from "./i18n";
type Language = 'pt-BR' | 'en-US' | 'es-ES';

const translations = {
  'pt-BR': {
    notice: 'Aviso',
    confirmation: 'Confirmação',
    ok: 'OK',
    confirm: 'Confirmar',
    cancel: 'Cancelar',
    error: 'Erro',
  },
  'en-US': {
    notice: 'Notice',
    confirmation: 'Confirmation',
    ok: 'OK',
    confirm: 'Confirm',
    cancel: 'Cancel',
    error: 'Error',
  },
  'es-ES': {
    notice: 'Aviso',
    confirmation: 'Confirmación',
    ok: 'Aceptar',
    confirm: 'Confirmar',
    cancel: 'Cancelar',
    error: 'Error',
  },
};

function getTranslations() {
  return translations[getCurrentLanguage()];
}

interface DialogOptions {
  title?: string;
  message: string;
  confirmText?: string;
  cancelText?: string;
  danger?: boolean;
  confirmation?: boolean;
}

function showDialog(options: DialogOptions): Promise<boolean> {
  return new Promise((resolve) => {
    const t = getTranslations();

    const dialog = document.createElement('dialog');
    dialog.className = 'cobble-dialog';

    const heading = document.createElement('h2');
    heading.textContent = options.title ?? (
      options.confirmation ? t.confirmation : t.notice
    );

    const message = document.createElement('p');
    message.className = 'cobble-dialog-message';
    message.textContent = options.message;

    const actions = document.createElement('div');
    actions.className = 'cobble-dialog-actions';

    const confirm = document.createElement('button');
    confirm.type = 'button';
    confirm.className = options.danger
      ? 'cobble-dialog-danger'
      : 'cobble-dialog-primary';

    confirm.textContent = options.confirmText ?? (
      options.confirmation ? t.confirm : t.ok
    );

    function finish(result: boolean) {
      dialog.close();
      dialog.remove();
      resolve(result);
    }

    if (options.confirmation) {
      const cancel = document.createElement('button');

      cancel.type = 'button';
      cancel.className = 'cobble-dialog-secondary';
      cancel.textContent = options.cancelText ?? t.cancel;

      cancel.addEventListener('click', () => finish(false));
      cancel.autofocus = true;

      actions.append(cancel);
    }

    confirm.addEventListener('click', () => finish(true));

    dialog.addEventListener('cancel', (event) => {
      event.preventDefault();
      finish(false);
    });

    actions.append(confirm);
    dialog.append(heading, message, actions);

    document.body.append(dialog);
    dialog.showModal();
  });
}

export async function showAlert(
  message: string,
  title?: string
): Promise<void> {
  await showDialog({ message, title });
}

export async function showError(
  message: string,
  title?: string
): Promise<void> {
  await showDialog({
    message,
    title: title ?? getTranslations().error,
  });
}

export function showConfirm(
  message: string,
  title?: string,
  danger = false,
  confirmText?: string
): Promise<boolean> {
  return showDialog({
    message,
    title,
    danger,
    confirmText,
    confirmation: true,
  });
}