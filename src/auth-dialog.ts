import { getCurrentLanguage } from "./i18n";
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { showError } from './dialogs';

const translations = {
  'pt-BR': {
    title: 'Entrar com a Microsoft',
    description: 'Insira este código na página oficial da Microsoft aberta no navegador. Insira o código somente se você iniciou este login.',
    accountWarning: 'Certifique-se de utilizar a conta Microsoft que possui o Minecraft Java Edition.',
    cancel: 'Cancelar',
    cancelling: 'Cancelando...',
    waiting: 'Aguardando autenticação...',
    error: 'Erro de autenticação',
  },
  'en-US': {
    title: 'Microsoft sign-in',
    description: 'Enter this code on the official Microsoft page opened in your browser. Only enter the code if you initiated this sign-in.',
    accountWarning: 'Make sure to use the Microsoft account that owns Minecraft Java Edition.',
    cancel: 'Cancel',
    cancelling: 'Cancelling...',
    waiting: 'Waiting for authentication...',
    error: 'Authentication error',
  },
  'es-ES': {
    title: 'Iniciar sesión con Microsoft',
    description: 'Introduce este código en la página oficial de Microsoft abierta en tu navegador. Introduce el código únicamente si has iniciado esta sesión.',
    accountWarning: 'Asegúrate de utilizar la cuenta de Microsoft que posee Minecraft Java Edition.',
    cancel: 'Cancelar',
    cancelling: 'Cancelando...',
    waiting: 'Esperando autenticación...',
    error: 'Error de autenticación',
  },
};

export async function loginMicrosoft(): Promise<unknown> {
  const language = getCurrentLanguage();

  const t =
    translations[language as keyof typeof translations]
    ?? translations['pt-BR'];

  let dialog: HTMLDialogElement | undefined;
  let cancelled = false;

  const dispose = await listen<{
    code: string;
    url: string;
  }>('microsoft-device-code', ({ payload }) => {
    dialog?.remove();

    const modal = document.createElement('dialog');
    dialog = modal;
    modal.className = 'microsoft-device-dialog';

    const heading = document.createElement('h2');
    heading.textContent = t.title;

    const description = document.createElement('p');
    description.textContent = t.description;

    const warning = document.createElement('p');
    warning.className = 'microsoft-account-warning';
    warning.textContent = t.accountWarning;

    const code = document.createElement('strong');
    code.className = 'microsoft-device-code';
    code.textContent = payload.code;

    const address = document.createElement('p');
    address.textContent = payload.url;

    const status = document.createElement('p');
    status.textContent = t.waiting;

    const cancel = document.createElement('button');
    cancel.type = 'button';
    cancel.className = 'secondary-button';
    cancel.textContent = t.cancel;

    const stop = () => {
      if (cancel.disabled) return;

      cancelled = true;
      cancel.disabled = true;
      cancel.textContent = t.cancelling;

      void invoke('dispatch', {
        operation: 'cancel-microsoft-login',
        input: null,
      }).catch(() => {
        cancelled = false;
        cancel.disabled = false;
        cancel.textContent = t.cancel;
      });
    };

    cancel.addEventListener('click', stop);

    modal.addEventListener('cancel', event => {
      event.preventDefault();
      stop();
    });

    modal.append(
      heading,
      description,
      warning,
      code,
      address,
      status,
      cancel
    );

    document.body.append(modal);
    modal.showModal();
  });

  try {
    const result = await invoke('dispatch', {
      operation: 'login-microsoft',
      input: null,
    });

    console.info('[Microsoft Auth] Success');

    return result;

  } catch (error) {
    dialog?.remove();
    dialog = undefined;

    console.error('[Microsoft Auth]', error);

    if (!cancelled) {
      await showError(String(error), t.error);
    }

    throw error;

  } finally {
    dispose();
    dialog?.remove();
  }
}