import shot from '../assets/brik-studio.png'

/** Placeholder for the Roblox Studio integration. It shows what the feature will do and says it is not here yet. */
export default function StudioView() {
  return (
    <section aria-label="Brik Studio" className="min-w-0 flex-1 overflow-y-auto">
      <div className="mx-auto w-full max-w-5xl px-6 py-14">
        <h1 className="display text-6xl">Brik Studio</h1>
        <p className="mt-5 max-w-xl leading-relaxed text-mute">Edit your scripts directly inside Roblox Studio. Brik reads the script you have open, proposes the change, and writes it only when you approve.</p>
        <figure className="mt-10">
          <img src={shot} alt="Brik AI docked inside Roblox Studio, showing a change applied to the CoinService script" className="w-full rounded-lg border border-neutral-800 shadow-[0_40px_80px_-20px_#000]" />
        </figure>
        <div className="mt-12 border-t border-line pt-8">
          <p className="display text-5xl">Coming Soon</p>
          <p className="mt-4 text-mute">Don't worry, it would also be free of cost ; )</p>
        </div>
      </div>
    </section>
  )
}
