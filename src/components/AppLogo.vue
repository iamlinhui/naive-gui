<script setup lang="ts">
import { useId } from "vue";

withDefaults(
  defineProps<{
    size?: number;
    glow?: boolean;
  }>(),
  {
    size: 20,
    glow: false,
  },
);

const uid = useId();
const id = (name: string) => `${name}-${uid}`;
</script>

<template>
  <svg
    xmlns="http://www.w3.org/2000/svg"
    viewBox="0 0 1024 1024"
    :width="size"
    :height="size"
    class="app-logo"
    :class="{ glow }"
    aria-hidden="true"
  >
    <defs>
      <linearGradient :id="id('bg')" x1="120" y1="80" x2="904" y2="944" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#0B1220" />
        <stop offset="52%" stop-color="#0F2638" />
        <stop offset="100%" stop-color="#0D3830" />
      </linearGradient>
      <radialGradient :id="id('emerald')" cx="76%" cy="22%" r="62%" gradientUnits="objectBoundingBox">
        <stop offset="0%" stop-color="#34D399" stop-opacity="0.34" />
        <stop offset="55%" stop-color="#2080F0" stop-opacity="0.12" />
        <stop offset="100%" stop-color="#0B1220" stop-opacity="0" />
      </radialGradient>
      <radialGradient :id="id('bottom')" cx="28%" cy="84%" r="54%" gradientUnits="objectBoundingBox">
        <stop offset="0%" stop-color="#2080F0" stop-opacity="0.24" />
        <stop offset="100%" stop-color="#0B1220" stop-opacity="0" />
      </radialGradient>
      <linearGradient :id="id('shield')" x1="240" y1="180" x2="784" y2="860" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#60A5FA" stop-opacity="0.32" />
        <stop offset="50%" stop-color="#36D399" stop-opacity="0.26" />
        <stop offset="100%" stop-color="#34D399" stop-opacity="0.12" />
      </linearGradient>
      <linearGradient :id="id('pillar')" x1="512" y1="290" x2="512" y2="734" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#FFFFFF" />
        <stop offset="100%" stop-color="#D9F7EA" />
      </linearGradient>
      <linearGradient :id="id('aurora')" x1="330" y1="320" x2="694" y2="704" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#2080F0" />
        <stop offset="52%" stop-color="#18B872" />
        <stop offset="100%" stop-color="#34D399" />
      </linearGradient>
      <radialGradient :id="id('beacon')" cx="50%" cy="50%" r="50%">
        <stop offset="0%" stop-color="#4ADE80" stop-opacity="0.55" />
        <stop offset="100%" stop-color="#4ADE80" stop-opacity="0" />
      </radialGradient>
    </defs>

    <rect x="48" y="48" width="928" height="928" rx="220" :fill="`url(#${id('bg')})`" />
    <rect x="48" y="48" width="928" height="928" rx="220" :fill="`url(#${id('emerald')})`" />
    <rect x="48" y="48" width="928" height="928" rx="220" :fill="`url(#${id('bottom')})`" />
    <rect x="51" y="51" width="922" height="922" rx="217" fill="none" stroke="#FFFFFF" stroke-opacity="0.13" stroke-width="6" />

    <path
      d="M 512 162 L 788 264 V 528 C 788 696 664 812 512 868 C 360 812 236 696 236 528 V 264 Z"
      fill="#36D399"
      fill-opacity="0.035"
      :stroke="`url(#${id('shield')})`"
      stroke-width="14"
      stroke-linejoin="round"
    />

    <rect x="312" y="300" width="88" height="424" rx="44" :fill="`url(#${id('pillar')})`" />
    <rect x="624" y="300" width="88" height="424" rx="44" :fill="`url(#${id('pillar')})`" />

    <path
      d="M 356 344 L 668 680"
      fill="none"
      :stroke="`url(#${id('aurora')})`"
      stroke-width="88"
      stroke-linecap="round"
    />
    <path
      d="M 366 355 L 658 669"
      fill="none"
      stroke="#FFFFFF"
      stroke-opacity="0.22"
      stroke-width="16"
      stroke-linecap="round"
    />

    <circle cx="668" cy="344" r="46" :fill="`url(#${id('beacon')})`" />
    <circle cx="668" cy="344" r="22" fill="#18B872" />
    <circle cx="668" cy="344" r="13" fill="#4ADE80" />
  </svg>
</template>

<style scoped>
.app-logo {
  display: block;
  flex-shrink: 0;
}
.app-logo.glow {
  filter: drop-shadow(0 10px 26px rgba(24, 160, 88, 0.25));
}
</style>
