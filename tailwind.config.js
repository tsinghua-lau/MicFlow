/** @type {import('tailwindcss').Config} */
export default {
  content: [
    './index.html',
    './floating.html',
    './src/**/*.{vue,js,ts,jsx,tsx}',
  ],
  theme: {
    extend: {
      // 毛玻璃效果背景色
      colors: {
        'glass': 'rgba(255, 255, 255, 0.7)',
        'glass-dark': 'rgba(0, 0, 0, 0.6)',
      },
      // 自定义动画
      animation: {
        'pulse-slow': 'pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite',
        'fade-in': 'fadeIn 0.2s ease-out',
        'fade-out': 'fadeOut 0.2s ease-out',
        'slide-up': 'slideUp 0.3s ease-out',
      },
      keyframes: {
        fadeIn: {
          '0%': { opacity: '0' },
          '100%': { opacity: '1' },
        },
        fadeOut: {
          '0%': { opacity: '1' },
          '100%': { opacity: '0' },
        },
        slideUp: {
          '0%': { transform: 'translateY(10px)', opacity: '0' },
          '100%': { transform: 'translateY(0)', opacity: '1' },
        },
      },
      // 毛玻璃模糊度
      backdropBlur: {
        'xs': '2px',
      },
    },
  },
  plugins: [],
}
