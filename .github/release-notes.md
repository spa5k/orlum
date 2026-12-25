![The Orlum app](https://github.com/spa5k/orlum/raw/__TAG__/assets/release/release-hero.png)

**This is an early test version for Windows 11 (x64).** Expect bugs, and expect settings and commands to change between versions.

- **Install:** download the `.msi` below, open it and choose **Install**. It also upgrades an older version. More in the [README](https://github.com/spa5k/orlum/blob/__TAG__/README.md#install).
- **The installer is not signed yet,** so Windows may show "Windows protected your PC". Orlum's service runs as `LocalSystem`: compare the file with `SHA256SUMS.txt` before you choose **More info > Run anyway**.
- **Most device drivers are experimental.** They were written from protocol notes and have not run on the real hardware. If one misbehaves, switch it off on the device's page or with `orlum driver disable <driver>`.
- **Close other RGB software** (iCUE, Synapse, MSI Center, OpenRGB) while you test.
- **Something wrong, or a device that works?** [Open an issue](https://github.com/spa5k/orlum/issues/new/choose).
