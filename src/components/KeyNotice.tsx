/** Shown wherever a key is entered or managed, so the person always knows where it lives. */
export default function KeyNotice({ company }: { company?: string }) {
  return (
    <div className="border-l-2 border-paper pl-4 text-sm leading-relaxed text-neutral-300">
      <p className="font-semibold text-paper">Your keys are saved inside your computer.</p>
      <p className="mt-2">
        Brik AI keeps each API key in your computer's secure store: Windows Credential Manager, the macOS Keychain or your Linux desktop's keyring.
        If that isn't available, it uses a private file in its own data folder and tells you in Settings. Keys are not stored in any cloud storage and they never go to Brik.
        A key is sent only to the company it belongs to{company ? ` (${company})` : ''}, together with your messages, when you chat with one of its models.
      </p>
      <p className="mt-2">
        If you find anything out of place, such as usage you don't recognise, reset the key. Remove it from Brik AI in Settings, then delete or regenerate it in that company's console.
      </p>
    </div>
  )
}
