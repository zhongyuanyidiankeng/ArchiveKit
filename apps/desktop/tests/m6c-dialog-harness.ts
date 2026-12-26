import { createApp, h, ref } from 'vue'
import Dialog from '../src/components/ui/Dialog.vue'
import Button from '../src/components/ui/Button.vue'
import '../src/styles/base.css'

const Harness = {
  setup() {
    const open = ref(false)
    return () =>
      h('main', { style: 'padding: 24px' }, [
        h(
          Button,
          { id: 'open-dialog', onClick: () => { open.value = true } },
          () => 'Open dialog',
        ),
        h(
          Dialog,
          {
            open: open.value,
            'onUpdate:open': (value: boolean) => { open.value = value },
            title: 'M6c Dialog harness',
            description: 'Escape should close this dialog and restore focus.',
            closeLabel: 'Close',
          },
          {
            default: () => h('p', { id: 'dialog-body' }, 'Dialog body content'),
            footer: () =>
              h(
                Button,
                { id: 'dialog-confirm', onClick: () => { open.value = false } },
                () => 'Done',
              ),
          },
        ),
      ])
  },
}

createApp(Harness).mount('#app')